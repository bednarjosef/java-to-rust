//! Objects of many values: each value stands with its name where the object is made, and not in a
//! long row that only the constructor can tell apart; and what is empty at first is said once.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, first_in, goes_first, parsed, still, times, type_name};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, Pat, Stmt};

/// How many values nobody tells apart by their order.
const MANY: usize = 8;

/// The same where the constructor has nothing to add to them.
const PLAIN: usize = 4;

/// How many lines all the objects can take that are made with names, if there are several places.
const LINES: usize = 80;

/// How many values are empty at first where that is said of all of them at once.
const EMPTY: usize = 6;

/// How many there are at least where the object has nothing else.
const ALL_EMPTY: usize = 3;

/// How many fields an object has from another one at least where only the others are said.
const KEPT: usize = 3;

/// A constructor that does nothing but fill its object.
struct Filler<'a> {
    params: Vec<String>,
    /// The fields with their values, those of parameters first and in the order of these.
    fields: Vec<(String, &'a Expr, Option<usize>)>,
    /// The parameter that has all of the other fields, and what they are taken from: `*base`.
    rest: Option<(usize, &'a Expr)>,
    whole: At,
}

/// Where such a constructor is called.
struct Site<'a> {
    of: (String, String),
    call: &'a syn::ExprCall,
    /// The statement that it is in, if it is the first of it that does something.
    before: Option<At>,
    /// Whether it is in a condition, where no object can be made without brackets.
    asked: bool,
    within: String,
}

/// The program with the names of the fields where a constructor took more values than anybody can tell
/// apart.
pub fn named(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut fillers: HashMap<(String, String), Filler> = HashMap::new();
    for item in &file.items {
        let syn::Item::Impl(i) = item else { continue };
        let Some(of) = type_name(&i.self_ty).filter(|_| i.trait_.is_none()) else { continue };
        for f in &i.items {
            if let syn::ImplItem::Fn(f) = f
                && let Some(filler) = filler(&of, f)
            {
                fillers.insert((of.clone(), f.sig.ident.to_string()), filler);
            }
        }
    }
    if fillers.is_empty() {
        return None;
    }
    let mut sites = Sites {
        fillers: &fillers,
        found: Vec::new(),
        other: HashSet::new(),
        within: String::new(),
        statement: None,
        asked: false,
    };
    sites.visit_file(&file);
    let Sites { mut found, mut other, .. } = sites;
    let reads = Reads::of(&file);
    let mut count: HashMap<(String, String), usize> = HashMap::new();
    for s in &found {
        *count.entry(s.of.clone()).or_default() += 1;
        let f = &fillers[&s.of];
        let args: Vec<&Expr> = s.call.args.iter().collect();
        let lost = |i: &usize| f.loses(*i);
        let kept = |i: usize| s.before.is_some() && args[..=i].iter().all(|a| reads.only(a));
        // What has the other fields comes last then.
        let last = || match f.rest {
            Some((i, _)) => {
                shared(args[i], &file).is_some() && args.iter().all(|a| still(a) || reads.only(a))
            }
            None => true,
        };
        let fine = args.len() == f.params.len()
            && !s.asked
            && last()
            && (0..args.len()).filter(lost).all(|i| still(args[i]) || kept(i));
        if !fine {
            other.insert(s.of.clone());
        }
    }
    let wanted = |of: &(String, String)| {
        let n = count.get(of).copied().unwrap_or(0);
        !other.contains(of) && (n == 1 || n > 1 && n * fillers[of].fields.len() <= LINES)
    };
    // The inner ones first: they are among the values of the outer ones.
    found.retain(|s| wanted(&s.of));
    if found.is_empty() {
        return None;
    }
    found.sort_by_key(|s| at(s.call).len());
    let mut edits = Edits::new(text);
    for s in &found {
        let f = &fillers[&s.of];
        let mut out = format!("{} {{\n", if s.within == s.of.0 { "Self" } else { &s.of.0 });
        for (name, value, of) in &f.fields {
            let value = match of {
                Some(i) => {
                    let arg = &s.call.args[*i];
                    given(text, value, arg, &f.params[*i], &edits.rendered(&at(arg)))?
                }
                None => edits.text(&at(*value)).to_string(),
            };
            out.push_str(&match value == *name {
                true => format!("{name},\n"),
                false => format!("{name}: {value},\n"),
            });
        }
        if let Some((i, value)) = f.rest {
            let arg = &s.call.args[i];
            let value = given(text, value, arg, &f.params[i], &edits.rendered(&at(arg)))?;
            let deref = if shared(arg, &file)? { "*" } else { "" };
            out.push_str(&format!("..{deref}{value}\n"));
        }
        out.push('}');
        for (i, arg) in s.call.args.iter().enumerate() {
            let lost = f.loses(i) && !still(arg);
            if let Some(before) = s.before.as_ref().filter(|_| lost) {
                edits.put(before.start..before.start, format!("{};\n", edits.text(&at(arg))));
            }
        }
        edits.instead(at(s.call), out);
    }
    for (of, f) in &fillers {
        if wanted(of) {
            edits.without(f.whole.clone());
        }
    }
    Some(edits.rendered(&(0..text.len())))
}

impl Filler<'_> {
    /// Whether nothing is made of what the constructor is given there.
    fn loses(&self, i: usize) -> bool {
        self.rest.is_none_or(|(rest, _)| rest != i) && !self.fields.iter().any(|(.., of)| *of == Some(i))
    }
}

/// Whether what an object with most of the fields is taken from is behind something, for a loan of
/// what a function of the program gives; there is no answer where that takes the types to tell.
fn shared(arg: &Expr, file: &syn::File) -> Option<bool> {
    let Expr::Reference(r) = arg else { return Some(false) };
    let Expr::Call(c) = &*r.expr else { return None };
    let Expr::Path(p) = &*c.func else { return None };
    let name = &p.path.segments.last()?.ident;
    let mut all = all_functions(file).filter(|(.., sig, _)| sig.ident == *name);
    let syn::ReturnType::Type(_, gives) = &all.next()?.2.output else { return None };
    let behind = matches!(type_name(gives)?.as_str(), "Rc" | "Box" | "Arc");
    all.next().is_none().then_some(behind)
}

/// The function as such a constructor, if it is one with many values.
fn filler<'a>(of: &str, f: &'a syn::ImplItemFn) -> Option<Filler<'a>> {
    let (Stmt::Expr(Expr::Struct(made), None), before) = f.block.stmts.split_last()? else { return None };
    // What a parameter is made into first.
    let mut worked: HashMap<String, &Expr> = HashMap::new();
    for s in before {
        let Stmt::Local(syn::Local { pat: Pat::Ident(name), init: Some(init), .. }) = s else { return None };
        if name.mutability.is_some() || init.diverge.is_some() {
            return None;
        }
        worked.insert(name.ident.to_string(), &init.expr);
    }
    if f.sig.inputs.len() < PLAIN || !f.sig.generics.params.is_empty() {
        return None;
    }
    if !made.path.is_ident("Self") && !made.path.is_ident(of) {
        return None;
    }
    let mut params = Vec::new();
    for p in &f.sig.inputs {
        let syn::FnArg::Typed(p) = p else { return None };
        let Pat::Ident(name) = &*p.pat else { return None };
        if name.mutability.is_some() || name.by_ref.is_some() {
            return None;
        }
        params.push(name.ident.to_string());
    }
    let mut fields = Vec::new();
    let mut used = vec![0; params.len()];
    let mut left: HashSet<String> = worked.keys().cloned().collect();
    for v in &made.fields {
        let syn::Member::Named(name) = &v.member else { return None };
        let mut value = &v.expr;
        if let Expr::Path(p) = value
            && let Some(first) = p.path.get_ident().map(|n| n.to_string()).filter(|n| left.remove(n))
        {
            value = worked[&first];
        }
        let mut of = None;
        for (i, p) in params.iter().enumerate() {
            let place = place(value, p)?;
            used[i] += usize::from(place.is_some());
            if place.is_some() && of.replace(i).is_some() {
                return None;
            }
        }
        // The names of what was worked out first are not known elsewhere.
        let inner = worked.keys().any(|n| {
            !params.contains(n) && times(value.to_token_stream(), &syn::Ident::new(n, name.span())) > 0
        });
        if inner || of.is_none() && !(still(value) || empty(value)) {
            return None;
        }
        fields.push((name.to_string(), value, of));
    }
    let rest = match &made.rest {
        Some(from) if worked.is_empty() => {
            let i = params.iter().position(|p| place(from, p).flatten().is_some())?;
            used[i] += 1;
            Some((i, &**from))
        }
        Some(_) => return None,
        None => None,
    };
    let plain = fields.iter().all(|(.., of)| of.is_some());
    if used.iter().any(|n| *n > 1) || !left.is_empty() || !plain && params.len() < MANY {
        return None;
    }
    fields.sort_by_key(|(.., of)| of.unwrap_or(usize::MAX));
    Some(Filler { params, fields, rest, whole: at(f) })
}

/// Where a value has the parameter, if it does: only one place that is worked out in any case can be
/// given something else. Without an answer for all others.
fn place(value: &Expr, param: &str) -> Option<Option<At>> {
    struct Places<'p>(&'p str, Vec<At>, bool);
    impl Places<'_> {
        fn binds(&self, p: &impl ToTokens) -> bool {
            times(p.to_token_stream(), &syn::Ident::new(self.0, proc_macro2::Span::call_site())) > 0
        }
    }
    impl<'a> Visit<'a> for Places<'_> {
        fn visit_expr(&mut self, e: &'a Expr) {
            match e {
                Expr::Path(p) if p.path.is_ident(self.0) => self.1.push(at(e)),
                // From there on the name is that of what is there.
                Expr::If(i) => match &*i.cond {
                    Expr::Let(l) if self.binds(&l.pat) => {
                        self.visit_expr(&l.expr);
                        i.else_branch.iter().for_each(|(_, e)| self.visit_expr(e));
                    }
                    _ => visit::visit_expr(self, e),
                },
                Expr::Closure(c) if c.inputs.iter().any(|p| self.binds(p)) => {}
                Expr::Macro(m) => self.2 |= self.binds(&m.mac.tokens),
                _ => visit::visit_expr(self, e),
            }
        }
    }
    let mut places = Places(param, Vec::new(), false);
    places.visit_expr(value);
    match &places.1[..] {
        _ if places.2 => None,
        [] => Some(None),
        [one] if first_in(value, one) => Some(Some(one.clone())),
        _ => None,
    }
}

/// The value of a field with the argument, whose text is `said`, in the place of the parameter.
fn given(text: &str, value: &Expr, arg: &Expr, param: &str, said: &str) -> Option<String> {
    let mut place = place(value, param)??;
    // What is asked of it, or read through it.
    struct Around(At, Option<(At, bool)>);
    impl<'a> Visit<'a> for Around {
        fn visit_expr(&mut self, e: &'a Expr) {
            match e {
                Expr::MethodCall(c) if at(&c.receiver) == self.0 => self.1 = Some((self.0.clone(), false)),
                Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) && at(&u.expr) == self.0 => {
                    self.1 = Some((at(e), true));
                }
                Expr::Binary(_) | Expr::Cast(_) | Expr::Field(_) | Expr::Index(_) => {
                    self.1 = Some((self.0.clone(), false));
                }
                _ => {}
            }
            visit::visit_expr(self, e);
        }
    }
    let mut around = Around(place.clone(), None);
    around.visit_expr(value);
    let lent = match arg {
        Expr::Reference(r) if r.mutability.is_none() => {
            Some((said.trim_start_matches('&').trim_start().to_string(), &*r.expr))
        }
        _ => None,
    };
    let alone = |e: &Expr| {
        use Expr::*;
        matches!(
            e,
            Path(_) | Lit(_) | Field(_) | MethodCall(_) | Call(_) | Index(_) | Paren(_) | Macro(_) | Try(_)
        )
    };
    let said = match (around.1, lent) {
        (None, _) => said.to_string(),
        (Some((whole, true)), Some((said, _))) => {
            place = whole;
            said
        }
        (Some((_, false)), Some((said, e))) if alone(e) => said,
        _ if alone(arg) => said.to_string(),
        _ => format!("({said})"),
    };
    let all = at(value);
    Some(format!("{}{said}{}", &text[all.start..place.start], &text[place.end..all.end]))
}

struct Sites<'a> {
    fillers: &'a HashMap<(String, String), Filler<'a>>,
    found: Vec<Site<'a>>,
    /// Those that are more than called.
    other: HashSet<(String, String)>,
    /// The type whose functions these are, the statement, and whether that is the condition of one.
    within: String,
    statement: Option<&'a Stmt>,
    asked: bool,
}

impl<'a> Sites<'a> {
    /// The constructor that a path names.
    fn named(&self, path: &syn::Path) -> Option<(String, String)> {
        let mut parts = path.segments.iter().rev().map(|s| s.ident.to_string());
        let (name, of) = (parts.next()?, parts.next()?);
        let of = if of == "Self" { self.within.clone() } else { of };
        Some((of, name)).filter(|k| self.fillers.contains_key(k))
    }

    fn asked(&mut self, condition: &'a Expr) {
        let before = std::mem::replace(&mut self.asked, true);
        self.visit_expr(condition);
        self.asked = before;
    }
}

impl<'a> Visit<'a> for Sites<'a> {
    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        self.within = type_name(&i.self_ty).unwrap_or_default();
        visit::visit_item_impl(self, i);
        self.within.clear();
    }

    fn visit_block(&mut self, b: &'a syn::Block) {
        let before = std::mem::replace(&mut self.asked, false);
        visit::visit_block(self, b);
        self.asked = before;
    }

    fn visit_stmt(&mut self, s: &'a Stmt) {
        let before = self.statement.replace(s);
        visit::visit_stmt(self, s);
        self.statement = before;
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::If(i) => {
                self.asked(&i.cond);
                self.visit_block(&i.then_branch);
                if let Some((_, e)) = &i.else_branch {
                    self.visit_expr(e);
                }
            }
            Expr::While(w) => {
                self.asked(&w.cond);
                self.visit_block(&w.body);
            }
            Expr::ForLoop(l) => {
                self.asked(&l.expr);
                self.visit_block(&l.body);
            }
            Expr::Match(m) => {
                self.asked(&m.expr);
                let before = std::mem::replace(&mut self.asked, false);
                m.arms.iter().for_each(|a| self.visit_arm(a));
                self.asked = before;
            }
            Expr::Call(c) => {
                match &*c.func {
                    Expr::Path(p) if self.named(&p.path).is_some() => {
                        let of = self.named(&p.path).unwrap_or_default();
                        let first = self.statement.filter(|s| goes_first(s, &at(c)));
                        let (before, within) = (first.map(at), self.within.clone());
                        self.found.push(Site { of, call: c, before, asked: self.asked, within });
                    }
                    func => self.visit_expr(func),
                }
                let before = std::mem::replace(&mut self.asked, false);
                c.args.iter().for_each(|a| self.visit_expr(a));
                self.asked = before;
            }
            Expr::Path(p) => self.other.extend(self.named(&p.path)),
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        // What is in a macro stays as it is.
        let said = m.tokens.to_string().replace(' ', "");
        for (of, name) in self.fillers.keys() {
            if said.contains(&format!("{of}::{name}")) || said.contains(&format!("Self::{name}")) {
                self.other.insert((of.clone(), name.clone()));
            }
        }
    }
}

/// The functions of the program that change what they are given, and those that do not.
struct Reads(HashMap<String, bool>);

impl Reads {
    fn of(file: &syn::File) -> Reads {
        let mut out: HashMap<String, bool> = HashMap::new();
        for (.., sig, _) in all_functions(file) {
            let changes = sig.inputs.iter().any(|p| match p {
                syn::FnArg::Receiver(r) => r.reference.is_some() && r.mutability.is_some(),
                syn::FnArg::Typed(p) => p.ty.to_token_stream().to_string().contains("mut "),
            });
            *out.entry(sig.ident.to_string()).or_default() |= changes;
        }
        Reads(out)
    }

    /// Whether the expression only looks things up, so that it can be worked out before others of
    /// the kind.
    fn only(&self, e: &Expr) -> bool {
        struct Looks<'r>(&'r Reads, bool);
        impl<'a> Visit<'a> for Looks<'_> {
            fn visit_expr(&mut self, e: &'a Expr) {
                self.1 &= match e {
                    Expr::MethodCall(c) => self.0.asks(&c.method.to_string()),
                    Expr::Call(c) => match &*c.func {
                        Expr::Path(p) => {
                            let name = p.path.segments.last().map(|s| s.ident.to_string());
                            name.is_some_and(|n| n.starts_with(char::is_uppercase) || self.0.asks(&n))
                        }
                        _ => false,
                    },
                    Expr::Assign(_) | Expr::Macro(_) | Expr::Return(_) | Expr::Closure(_) => false,
                    Expr::Binary(b) => !super::syntax::is_assignment(&b.op),
                    _ => true,
                };
                visit::visit_expr(self, e);
            }
        }
        let mut looks = Looks(self, true);
        looks.visit_expr(e);
        looks.1
    }

    fn asks(&self, name: &str) -> bool {
        const LOOKS: [&str; 17] = [
            "to_string",
            "clone",
            "as_str",
            "as_ref",
            "as_deref",
            "is_some",
            "is_none",
            "len",
            "is_empty",
            "unwrap",
            "get",
            "contains",
            "contains_key",
            "to_vec",
            "new",
            "min",
            "max",
        ];
        self.0.get(name).map_or(LOOKS.contains(&name), |changes| !changes)
    }
}

// ---- what is empty at first

/// The program where an object with many empty values says so once: `..Default::default()`.
pub fn defaults(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let structs = Structs::of(&file);
    let mut long = Long { structs: &structs, within: String::new(), found: Vec::new() };
    long.visit_file(&file);
    if long.found.is_empty() {
        return None;
    }
    // The inner ones first: they are among the values of the outer ones.
    long.found.sort_by_key(|(_, made)| at(*made).len());
    let mut edits = Edits::new(text);
    let mut said: HashSet<&String> = HashSet::new();
    for (of, made) in &long.found {
        let own: Vec<_> = made.fields.iter().filter(|f| !empty(&f.expr)).collect();
        let path = edits.text(&at(&made.path));
        let all = match own.is_empty() {
            true => format!("{path}::default()"),
            false => {
                let own: Vec<String> = own.iter().map(|f| edits.rendered(&at(*f))).collect();
                format!("{path} {{\n{},\n..Default::default()\n}}", own.join(",\n"))
            }
        };
        edits.instead(at(*made), all);
        said.insert(of);
    }
    said.into_iter().filter(|name| !structs.has.contains(*name)).for_each(|name| {
        structs.derive(name, "Default", &mut edits);
    });
    Some(edits.rendered(&(0..text.len())))
}

/// The program where an object that has most of what another of its kind has says only what differs:
/// `Self { width, ..self.clone() }`.
pub fn kept(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let structs = Structs::of(&file);
    let mut like = Like {
        text,
        structs: &structs,
        within: String::new(),
        known: Vec::new(),
        body: None,
        only: Vec::new(),
        deep: 0,
        found: Vec::new(),
    };
    like.visit_file(&file);
    if like.found.is_empty() {
        return None;
    }
    let mut edits = Edits::new(text);
    let mut said: HashSet<&String> = HashSet::new();
    for Alike { of, made, from, held, only } in &like.found {
        let own = made.fields.iter().filter(|f| kept_from(text, f).is_none_or(|(k, _)| k != *from));
        let own = own.map(|f| {
            let own = edits.rendered(&at(f));
            let (syn::Member::Named(name), Some(_)) = (&f.member, only) else { return own };
            // What the other one has in the field is of no use to anyone else.
            let copy = format!("{from}.{name}.clone()");
            if own.matches(&copy).count() == 1 { own.replace(&copy, &format!("{from}.{name}")) } else { own }
        });
        let own: Vec<String> = own.collect();
        let path = edits.text(&at(&made.path));
        let plain = structs.derives(of, "Copy");
        if let Some(Some(shared)) = only {
            let part = at(*shared);
            edits.put(part.start..at(&shared.args[0]).start, "");
            edits.put(at(&shared.args[0]).end..part.end, "");
        }
        let base = match held {
            _ if only.is_some() => from.to_string(),
            Held::Shared(lent) => format!("({}{from}).clone()", if *lent { "**" } else { "*" }),
            Held::Lent if plain => format!("*{from}"),
            Held::Own if plain => from.to_string(),
            // It takes over all that the other one has.
            _ if own.is_empty() && !made.fields.iter().any(|f| copied(text, f)) => from.to_string(),
            _ => format!("{from}.clone()"),
        };
        let all = match own.is_empty() {
            true => base,
            false => format!("{path} {{\n{},\n..{base}\n}}", own.join(",\n")),
        };
        if all.contains(".clone()") {
            said.insert(of);
        }
        edits.instead(at(*made), all);
    }
    said.into_iter().filter(|name| !structs.derives(name, "Clone")).for_each(|name| {
        structs.derive(name, "Clone", &mut edits);
    });
    Some(edits.rendered(&(0..text.len())))
}

/// The program where a struct derives `Clone` that has a `clone` which copies each of its fields.
pub fn cloned(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let structs = Structs::of(&file);
    let mut edits = Edits::new(text);
    let mut found = false;
    for item in &file.items {
        let syn::Item::Impl(i) = item else { continue };
        let name = type_name(&i.self_ty).filter(|_| i.trait_.is_none());
        let Some((name, s)) = name.and_then(|n| structs.all.get(&n).map(|s| (n, s))) else { continue };
        for f in &i.items {
            let syn::ImplItem::Fn(f) = f else { continue };
            let copies = |e: &syn::ExprStruct| {
                let each = |f| kept_from(text, f).is_some_and(|(from, _)| from == "self");
                e.rest.is_none() && e.fields.len() == s.fields.len() && e.fields.iter().all(each)
            };
            let all = matches!(&f.block.stmts[..], [Stmt::Expr(Expr::Struct(e), None)]
                if (e.path.is_ident("Self") || e.path.is_ident(&name)) && copies(e));
            if f.sig.ident != "clone" || f.sig.inputs.len() != 1 || !all {
                continue;
            }
            match &i.items[..] {
                [_] => edits.without(at(i)),
                _ => edits.without(at(f)),
            }
            if !structs.derives(&name, "Clone") {
                structs.derive(&name, "Clone", &mut edits);
            }
            found = true;
        }
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// The object that the value of a field is taken from, `x` of `width: x.width.clone()`, and whether
/// that makes a copy.
fn kept_from<'t>(text: &'t str, f: &syn::FieldValue) -> Option<(&'t str, bool)> {
    let syn::Member::Named(name) = &f.member else { return None };
    let (value, copied) = match &f.expr {
        Expr::MethodCall(c) if c.args.is_empty() && (c.method == "clone" || c.method == "to_vec") => {
            (&*c.receiver, true)
        }
        Expr::Call(c) if c.args.len() == 1 && at(&c.func).len() == "Rc::clone".len() => match &c.args[0] {
            Expr::Reference(r) if text[at(&c.func)] == *"Rc::clone" => (&*r.expr, true),
            _ => return None,
        },
        e => (e, false),
    };
    let Expr::Field(from) = value else { return None };
    let same = matches!(&from.member, syn::Member::Named(n) if n == name);
    (same && matches!(&*from.base, Expr::Path(p) if p.path.get_ident().is_some()))
        .then(|| (&text[at(&from.base)], copied))
}

fn copied(text: &str, f: &syn::FieldValue) -> bool {
    kept_from(text, f).is_some_and(|(_, copied)| copied)
}

/// The objects that have most of what another one of their kind has.
struct Like<'a, 's, 't> {
    text: &'t str,
    structs: &'s Structs<'a>,
    within: String,
    /// The parameters and variables that are an object, with the type, and how they have it.
    known: Vec<(String, String, Held)>,
    /// The function, where variables are looked at, and the places where it has the name of each of
    /// them, with the number of loops and closures around the variable, and the `Rc` that it is in.
    body: Option<&'a syn::Block>,
    only: Vec<(String, Vec<At>, usize, Option<&'a syn::ExprCall>)>,
    /// In how many loops and closures this is.
    deep: usize,
    found: Vec<Alike<'a, 't>>,
}

/// An object that has most of what another one of its kind has.
struct Alike<'a, 't> {
    of: String,
    made: &'a syn::ExprStruct,
    from: &'t str,
    held: Held,
    /// Nothing reads the other one after that, and it was put into this `Rc` for nothing.
    only: Option<Option<&'a syn::ExprCall>>,
}

/// How a name has its object.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    Own,
    Lent,
    /// In an `Rc`, which can be lent itself.
    Shared(bool),
}

/// The type of the object, and whether it is in an `Rc`.
fn object(ty: &syn::Type) -> Option<(String, bool)> {
    if let syn::Type::Path(p) = ty
        && let Some(last) = p.path.segments.last()
        && last.ident == "Rc"
        && let syn::PathArguments::AngleBracketed(of) = &last.arguments
        && let Some(syn::GenericArgument::Type(of)) = of.args.first()
    {
        return Some((type_name(of)?, true));
    }
    Some((type_name(ty)?, false))
}

impl<'a> Visit<'a> for Like<'a, '_, '_> {
    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        self.within = type_name(&i.self_ty).unwrap_or_default();
        visit::visit_item_impl(self, i);
        self.within.clear();
    }

    fn visit_signature(&mut self, s: &'a syn::Signature) {
        self.known.clear();
        for p in &s.inputs {
            let (name, of, lent) = match p {
                syn::FnArg::Receiver(r) if r.colon_token.is_none() => {
                    ("self".to_string(), Some((self.within.clone(), false)), r.reference.is_some())
                }
                syn::FnArg::Typed(p) => match (&*p.pat, &*p.ty) {
                    (Pat::Ident(name), syn::Type::Reference(ty)) => {
                        (name.ident.to_string(), object(&ty.elem), true)
                    }
                    (Pat::Ident(name), ty) => (name.ident.to_string(), object(ty), false),
                    _ => continue,
                },
                _ => continue,
            };
            let Some((of, shared)) = of else { continue };
            let held = match (shared, lent) {
                (true, lent) => Held::Shared(lent),
                (false, true) => Held::Lent,
                (false, false) => Held::Own,
            };
            self.known.push((name, if of == "Self" { self.within.clone() } else { of }, held));
        }
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        visit::visit_local(self, l);
        let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { return };
        // Another object has the name from here on.
        let name = name.ident.to_string();
        self.known.retain(|(n, _, _)| *n != name);
        self.only.retain(|(n, ..)| *n != name);
        let (made, shared) = match &*init.expr {
            Expr::Call(c) if c.args.len() == 1 && self.text[at(&c.func)] == *"Rc::new" => {
                (&c.args[0], Some(c))
            }
            e => (e, None),
        };
        if let Expr::Struct(made) = made
            && let Some(of) = made.path.get_ident()
        {
            let of = if of == "Self" { self.within.clone() } else { of.to_string() };
            if let Some(body) = self.body
                && let Pat::Ident(p) = &l.pat
            {
                let mut all = Vec::new();
                named_at(body.to_token_stream(), &p.ident, &mut all);
                self.only.push((name.clone(), all, self.deep, shared));
            }
            let held = if shared.is_some() { Held::Shared(false) } else { Held::Own };
            self.known.push((name, of, held));
        }
    }

    fn visit_block(&mut self, b: &'a syn::Block) {
        let outer = self.body;
        self.body = outer.or(Some(b));
        visit::visit_block(self, b);
        self.body = outer;
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        self.deep += 1;
        visit::visit_expr_closure(self, c);
        self.deep -= 1;
    }

    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        self.deep += 1;
        visit::visit_expr_for_loop(self, l);
        self.deep -= 1;
    }

    fn visit_expr_while(&mut self, l: &'a syn::ExprWhile) {
        self.deep += 1;
        visit::visit_expr_while(self, l);
        self.deep -= 1;
    }

    fn visit_expr_loop(&mut self, l: &'a syn::ExprLoop) {
        self.deep += 1;
        visit::visit_expr_loop(self, l);
        self.deep -= 1;
    }

    fn visit_expr_struct(&mut self, s: &'a syn::ExprStruct) {
        visit::visit_expr_struct(self, s);
        let of = match s.path.get_ident().map(|i| i.to_string()) {
            Some(name) if name == "Self" => self.within.clone(),
            Some(name) => name,
            None => return,
        };
        let froms: Vec<(&str, bool)> = s.fields.iter().filter_map(|f| kept_from(self.text, f)).collect();
        let Some((from, _)) = froms.first() else { return };
        let same = froms.iter().filter(|(f, _)| f == from).count();
        let whole = same > 1 && self.structs.all.get(&of).is_some_and(|s| s.fields.len() == same);
        let known = self.known.iter().find(|(n, _, _)| n == from);
        // One that has all those fields is one of its kind, or rustc says that it is not.
        let held = match known {
            Some((_, ty, held)) if *ty == of => *held,
            None if whole => Held::Own,
            _ => return,
        };
        // What is copied for nothing is not much.
        let few = s.fields.len() - same <= same;
        let only = self.only.iter().find(|(n, ..)| n == from).filter(|(_, all, deep, shared)| {
            let last = all.iter().all(|place| place.end <= at(s).end);
            // Without the `Rc`, there are only its fields and methods.
            let parts = || all.iter().skip(1).all(|place| self.text[place.end..].starts_with('.'));
            *deep == self.deep && last && (shared.is_none() || parts())
        });
        let only = only.map(|(.., shared)| *shared);
        // What a lent one gives away can be copied.
        let can = self.structs.can(&of, "Clone")
            || only.is_some()
            || whole && (held != Held::Own || !s.fields.iter().any(|f| copied(self.text, f)));
        if s.rest.is_none() && (same >= KEPT || whole) && few && can {
            self.found.push(Alike { of, made: s, from, held, only });
        }
    }
}

/// The places where the code has the name.
fn named_at(code: proc_macro2::TokenStream, name: &syn::Ident, out: &mut Vec<At>) {
    for t in code {
        match t {
            proc_macro2::TokenTree::Ident(i) if i == *name => out.push(at(&i)),
            proc_macro2::TokenTree::Group(g) => named_at(g.stream(), name, out),
            proc_macro2::TokenTree::Literal(l) if l.to_string().contains(&format!("{{{name}")) => {
                out.push(at(&l));
            }
            _ => {}
        }
    }
}

/// Whether the value is what a thing of its type is that nothing was put into.
pub fn empty(e: &Expr) -> bool {
    match e {
        Expr::Lit(l) => match &l.lit {
            syn::Lit::Int(n) => n.base10_digits() == "0",
            syn::Lit::Float(n) => n.base10_parse::<f64>().is_ok_and(|n| n == 0.0),
            syn::Lit::Bool(b) => !b.value,
            _ => false,
        },
        Expr::Path(p) => p.path.is_ident("None"),
        Expr::Macro(m) => m.mac.path.is_ident("vec") && m.mac.tokens.is_empty(),
        e => super::shorter::is_empty(e),
    }
}

/// The structs of the program, by their names.
pub struct Structs<'a> {
    pub all: HashMap<String, &'a syn::ItemStruct>,
    names: HashMap<String, &'a syn::Type>,
    /// Those that can be made with nothing in them already.
    pub has: HashSet<String>,
}

impl<'a> Structs<'a> {
    pub fn of(file: &'a syn::File) -> Structs<'a> {
        let mut out = Structs { all: HashMap::new(), names: HashMap::new(), has: HashSet::new() };
        for item in &file.items {
            match item {
                syn::Item::Struct(s) => {
                    let name = s.ident.to_string();
                    if s.attrs.iter().any(|a| a.to_token_stream().to_string().contains("Default")) {
                        out.has.insert(name.clone());
                    }
                    out.all.insert(name, s);
                }
                syn::Item::Type(t) => {
                    out.names.insert(t.ident.to_string(), &t.ty);
                }
                syn::Item::Impl(i) => {
                    let of = i.trait_.as_ref().and_then(|t| t.1.segments.last());
                    if of.is_some_and(|s| s.ident == "Default") {
                        out.has.extend(type_name(&i.self_ty));
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn derives(&self, name: &str, what: &str) -> bool {
        let says = |a: &syn::Attribute| {
            a.path().is_ident("derive")
                && times(a.to_token_stream(), &syn::Ident::new(what, proc_macro2::Span::call_site())) > 0
        };
        self.all.get(name).is_some_and(|s| s.attrs.iter().any(says))
    }

    /// Whether the struct derives the trait or, as all of its fields are plain, could.
    fn can(&self, name: &str, what: &str) -> bool {
        self.derives(name, what) || self.able(name)
    }

    fn derive(&self, name: &str, what: &str, edits: &mut Edits) {
        let s = self.all[name];
        let derives = s.attrs.iter().find(|a| a.path().is_ident("derive"));
        match derives.and_then(|a| a.meta.require_list().ok()) {
            Some(list) if !list.tokens.is_empty() => {
                let end = at(&list.tokens).end;
                edits.put(end..end, format!(", {what}"));
            }
            _ => edits.put(at(s).start..at(s).start, format!("#[derive({what})]\n")),
        }
    }

    /// Whether the struct has an empty form that costs nothing to make.
    pub fn able(&self, name: &str) -> bool {
        self.all.get(name).is_some_and(|s| {
            s.generics.params.is_empty()
                && matches!(s.fields, syn::Fields::Named(_))
                && s.fields.iter().all(|f| self.empty(&f.ty, 0))
        })
    }

    /// Whether a thing of the type can have nothing in it.
    pub fn empty(&self, ty: &syn::Type, depth: usize) -> bool {
        const PLAIN: [&str; 29] = [
            "i8",
            "i16",
            "i32",
            "i64",
            "i128",
            "isize",
            "u8",
            "u16",
            "u32",
            "u64",
            "u128",
            "usize",
            "f32",
            "f64",
            "bool",
            "char",
            "String",
            "Vec",
            "VecDeque",
            "HashMap",
            "HashSet",
            "BTreeMap",
            "BTreeSet",
            "IndexMap",
            "IndexSet",
            "FxHashMap",
            "FxHashSet",
            "Option",
            "BinaryHeap",
        ];
        match ty {
            syn::Type::Path(p) => p.path.segments.last().is_some_and(|s| {
                let name = s.ident.to_string();
                PLAIN.contains(&name.as_str())
                    || depth < 4 && self.names.get(&name).is_some_and(|ty| self.empty(ty, depth + 1))
            }),
            syn::Type::Tuple(t) => t.elems.iter().all(|ty| self.empty(ty, depth)),
            syn::Type::Reference(r) => r.elem.to_token_stream().to_string() == "str",
            syn::Type::Array(a) => {
                let few = match &a.len {
                    Expr::Lit(l) => l.lit.to_token_stream().to_string().parse().is_ok_and(|n: usize| n <= 32),
                    _ => false,
                };
                few && self.empty(&a.elem, depth)
            }
            _ => false,
        }
    }
}

/// The objects with many empty values.
struct Long<'a, 's> {
    structs: &'s Structs<'a>,
    within: String,
    found: Vec<(String, &'a syn::ExprStruct)>,
}

impl<'a> Visit<'a> for Long<'a, '_> {
    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        self.within = type_name(&i.self_ty).unwrap_or_default();
        visit::visit_item_impl(self, i);
        self.within.clear();
    }

    // What is known before the program runs has no such form.
    fn visit_item_const(&mut self, _: &'a syn::ItemConst) {}
    fn visit_item_static(&mut self, _: &'a syn::ItemStatic) {}
    fn visit_impl_item_const(&mut self, _: &'a syn::ImplItemConst) {}

    fn visit_expr_struct(&mut self, s: &'a syn::ExprStruct) {
        let of = match s.path.get_ident().map(|i| i.to_string()) {
            Some(name) if name == "Self" => Some(self.within.clone()),
            name => name,
        };
        if let Some(of) = of
            && s.rest.is_none()
            && let fields = s.fields.iter().filter(|f| empty(&f.expr)).count()
            && fields >= if fields == s.fields.len() { ALL_EMPTY } else { EMPTY }
            && self.structs.able(&of)
        {
            self.found.push((of, s));
        }
        visit::visit_expr_struct(self, s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "struct Table {\nname: String,\na: i32,\nb: i32,\nc: i32,\nd: i32,\ne: i32,\nf: i32,
g: bool,\nrows: Vec<i32>,\n}\n";

    #[test]
    fn many_values_stand_with_their_names() {
        let text = format!(
            "{TABLE}impl Table {{
fn new(name: &str, a: i32, b: i32, c: i32, d: i32, _unread: i32, e: i32, f: i32, g: bool) -> Self {{
Self {{ name: name.to_string(), b, a, c, d, e, f, g, rows: Vec::new() }}
}}
}}
impl Source {{
fn read(&self, at: usize) -> Result<i32, String> {{
self.values.get(at).copied().ok_or(String::new())
}}
fn table(&self, title: &String) -> Result<Table, String> {{
let first = self.read(0)?;
Ok(Table::new(&title, first, self.read(1)?, 3, 4, self.read(5)?, -1, first + 1, true))
}}
}}\n"
        );
        let new = named(&text).unwrap();
        assert!(!new.contains("fn new"));
        let made = "self.read(5)?;\nOk(Table {\nname: title.to_string(),\na: first,\nb: self.read(1)?,\nc: 3,
d: 4,\ne: -1,\nf: first + 1,\ng: true,\nrows: Vec::new(),\n})";
        assert!(new.contains(made), "{new}");
    }

    #[test]
    fn what_has_the_other_fields_comes_last() {
        let text = format!(
            "{TABLE}impl Table {{
fn sized(base: &Self, a: i32, b: i32, c: i32, d: i32) -> Self {{
Self {{ a, b, c, d, ..*base }}
}}
}}
fn plain(e: i32) -> Rc<Table> {{
Rc::default()
}}
fn table(data: &Data) -> Table {{
Table::sized(&plain(data.e), data.a, data.b, 3, data.size.max(1))
}}\n"
        );
        let new = named(&text).unwrap();
        let made = "Table {\na: data.a,\nb: data.b,\nc: 3,\nd: data.size.max(1),\n..*plain(data.e)\n}";
        assert!(new.contains(made) && !new.contains("fn sized"), "{new}");
        // Whether that is a table or something with one, only its type can say.
        assert_eq!(named(&text.replace("&plain(data.e)", "&data.base")), None);
    }

    #[test]
    fn a_row_of_values_stays_where_a_condition_makes_the_object() {
        let text = format!(
            "{TABLE}impl Table {{
fn new(name: String, a: i32, b: i32, c: i32, d: i32, e: i32, f: i32, g: bool) -> Self {{
Self {{ name, a, b, c, d, e, f, g, rows: Vec::new() }}
}}
}}
fn main() {{
if Table::new(String::new(), 1, 2, 3, 4, 5, 6, true).a > 0 {{
println!();
}}
}}\n"
        );
        assert_eq!(named(&text), None);
    }

    #[test]
    fn only_what_differs_is_said() {
        let text = format!(
            "{TABLE}impl Table {{
fn renamed(&self, name: String) -> Self {{
Self {{ name, a: self.a, b: self.b, c: 1, d: self.d, e: self.e, f: self.f, g: true, rows: self.rows.clone() }}
}}
}}\n"
        );
        let new = kept(&text).unwrap();
        assert!(new.contains("#[derive(Clone)]\nstruct Table"), "{new}");
        assert!(new.contains("Self {\nname,\nc: 1,\ng: true,\n..self.clone()\n}"), "{new}");
    }

    #[test]
    fn an_object_that_only_another_one_reads_is_given_to_it() {
        let text = format!(
            "{TABLE}fn table(name: String) -> Rc<Table> {{
let first = Rc::new(Table {{ name, a: 1, b: 2, c: 3, d: 4, e: 5, f: 6, g: true, rows: vec![1] }});
Rc::new(Table {{ name: first.name.clone(), a: first.a, b: first.b, c: first.c, d: first.d, e: first.e, \
f: first.f, g: first.g, rows: more(first.rows.clone(), 2) }})
}}\n"
        );
        let new = kept(&text).unwrap();
        assert!(new.contains("let first = Table {"), "{new}");
        assert!(new.contains("rows: vec![1] };"), "{new}");
        assert!(new.contains("Rc::new(Table {\nrows: more(first.rows, 2),\n..first\n})"), "{new}");
        assert!(!new.contains("Clone"), "{new}");
        let looked = text.replace("\nRc::new", "\nprintln!(\"{}\", first.a);\nRc::new");
        assert!(kept(&looked).unwrap().contains("..first\n})"));
        let shown = text.replace("\nRc::new", "\nshow(&first);\nRc::new");
        let new = kept(&shown).unwrap();
        assert!(new.contains("..(*first).clone()"), "{new}");
    }

    #[test]
    fn a_copy_of_all_fields_is_derived() {
        let text = "#[derive(Debug)]\nstruct Pair {\na: i32,\nb: String,\n}\nimpl Pair {
fn clone(&self) -> Self {\nSelf { b: self.b.clone(), a: self.a }\n}\nfn a(&self) -> i32 {\nself.a\n}\n}\n";
        let new = cloned(text).unwrap();
        assert!(new.contains("#[derive(Debug, Clone)]"), "{new}");
        assert!(!new.contains("fn clone"), "{new}");
        assert_eq!(cloned(&text.replace("a: self.a", "a: 1")), None);
    }

    #[test]
    fn what_is_empty_is_said_once() {
        let text = format!(
            "#[derive(Clone, Debug)]\n{TABLE}fn table(name: String) -> Table {{
Table {{ name, a: 0, b: 0, c: 1, d: 0, e: 0, f: 0, g: false, rows: Vec::new() }}
}}\n"
        );
        let new = defaults(&text).unwrap();
        assert!(new.contains("#[derive(Clone, Debug, Default)]"));
        assert!(new.contains("Table {\nname,\nc: 1,\n..Default::default()\n}"), "{new}");
        let pair = "struct Pair {\na: i32,\nb: String,\nc: bool,\n}\nfn pair() -> Pair {
Pair { a: 0, b: String::new(), c: false }\n}\n";
        assert!(defaults(pair).unwrap().contains("{\nPair::default()\n}"));
        assert_eq!(defaults(&pair.replace("a: 0", "a: 1")), None);
    }
}
