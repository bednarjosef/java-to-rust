//! An object of a known kind that a function asks for one part after the other is taken apart once:
//! `let Order::Timer { rounds, intervals, .. } = &*order else { unreachable!() };`. Where the function
//! changes what the object is found in, it holds the object itself meanwhile.

use super::walk::{Parent, Part, names_of, walk};
use super::{Accessor, Function, Kinds, only_fails, place, plain};
use crate::generate::edits::{At, Edits, at};
use crate::generate::snake;
use crate::generate::syntax::{
    all_fields, all_functions, arguments, is_assignment, parsed, times, type_name,
};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, Pat, Stmt};

/// What the methods of the standard library do that only look.
const LOOKS: [&str; 26] = [
    "len",
    "is_empty",
    "iter",
    "get",
    "contains",
    "contains_key",
    "first",
    "last",
    "clone",
    "cloned",
    "copied",
    "is_some",
    "is_none",
    "unwrap",
    "as_ref",
    "as_deref",
    "as_str",
    "min",
    "max",
    "abs",
    "map",
    "filter",
    "any",
    "all",
    "is_some_and",
    "to_string",
];

/// What is known of the program's fields.
struct Shared<'k> {
    kinds: &'k Kinds,
    /// The fields that hold an object of an enum in an `Rc`, and which.
    held: HashMap<String, String>,
    /// The fields that something gives another value.
    changed: HashSet<String>,
}

/// A read of a part of an object.
struct Use<'a> {
    at: At,
    /// Where the object is found, from what the function is given on.
    key: String,
    /// The same as the code there has it.
    found: &'static Expr,
    of: String,
    accessor: &'a Accessor,
    parent: Parent,
}

/// The program with objects that are taken apart, and the functions that are new, but for those of
/// `refused`.
pub fn unpacked(text: &str, refused: &HashSet<String>) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let kinds = Kinds::new(text, &file);
    let shared = Shared::of(text, &file, &kinds);
    if shared.held.is_empty() {
        return None;
    }
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    let mut each = |of: &str, all: At, name: &syn::Ident| {
        let key = format!("{of}::{name}");
        if refused.contains(&key) {
            return;
        }
        if let Some(new) = shared.rewritten(&text[all.clone()], of) {
            edits.put(all, new);
            changed.insert(key);
        }
    };
    for item in &file.items {
        match item {
            syn::Item::Fn(f) => each("", at(f), &f.sig.ident),
            syn::Item::Impl(i) => {
                let of = type_name(&i.self_ty).unwrap_or_default();
                for f in &i.items {
                    if let syn::ImplItem::Fn(f) = f {
                        each(&of, at(f), &f.sig.ident);
                    }
                }
            }
            _ => {}
        }
    }
    (!changed.is_empty()).then(|| (edits.rendered(&(0..text.len())), changed))
}

impl<'k> Shared<'k> {
    fn of(text: &str, file: &syn::File, kinds: &'k Kinds) -> Shared<'k> {
        let (mut held, mut other): (HashMap<String, String>, HashSet<String>) = Default::default();
        for (_, fields) in all_fields(file) {
            for f in fields {
                let Some(name) = f.ident.as_ref().map(ToString::to_string) else { continue };
                let ty = text[at(&f.ty)].to_string();
                match ty.strip_prefix("Rc<").and_then(|t| t.strip_suffix('>')) {
                    Some(of) if kinds.enums.contains_key(of) => {
                        if held.insert(name.clone(), of.to_string()).is_some_and(|known| known != of) {
                            other.insert(name);
                        }
                    }
                    _ if kinds.enums.contains_key(ty.trim_start_matches("Box<").trim_end_matches('>')) => {
                        other.insert(name);
                    }
                    _ => {}
                }
            }
        }
        held.retain(|name, _| !other.contains(name));
        struct Changes(HashSet<String>);
        impl Changes {
            fn place(&mut self, e: &Expr) {
                match e {
                    Expr::Field(f) => {
                        if let syn::Member::Named(name) = &f.member {
                            self.0.insert(name.to_string());
                        }
                    }
                    Expr::Index(i) => self.place(&i.expr),
                    Expr::Paren(p) => self.place(&p.expr),
                    _ => {}
                }
            }
        }
        impl<'a> Visit<'a> for Changes {
            fn visit_expr_assign(&mut self, a: &'a syn::ExprAssign) {
                self.place(&a.left);
                visit::visit_expr_assign(self, a);
            }
            fn visit_expr_binary(&mut self, b: &'a syn::ExprBinary) {
                if is_assignment(&b.op) {
                    self.place(&b.left);
                }
                visit::visit_expr_binary(self, b);
            }
            fn visit_expr_reference(&mut self, r: &'a syn::ExprReference) {
                // The borrow of a whole field; one of an element is for what is in that.
                if r.mutability.is_some() && !matches!(&*r.expr, Expr::Index(_)) {
                    self.place(&r.expr);
                }
                visit::visit_expr_reference(self, r);
            }
        }
        let mut changes = Changes(HashSet::new());
        all_functions(file).for_each(|(_, _, _, block)| changes.visit_block(block));
        held.retain(|name, _| !changes.0.contains(name));
        Shared { kinds, held, changed: changes.0 }
    }

    fn rewritten(&self, text: &str, of: &str) -> Option<String> {
        let item: syn::ImplItemFn = syn::parse_str(text).ok()?;
        let item: &'static syn::ImplItemFn = Box::leak(Box::new(item));
        let known = Names::of(item);
        let body = [Part::Stmts(&item.block.stmts)];
        let mut uses: Vec<Use> = Vec::new();
        walk(
            &body,
            "",
            &mut |e, parent| {
                let Expr::MethodCall(c) = e else { return };
                let found = place(&c.receiver);
                let Some((of, key)) = self.object(found, &known) else { return };
                let Some(accessor) = self.kinds.accessors.get(&(of.clone(), c.method.to_string())) else {
                    return;
                };
                if c.args.is_empty() {
                    uses.push(Use { at: at(e), key, found, of, accessor, parent: parent.clone() });
                }
            },
            &mut |_, _| {},
        );
        if uses.len() < 2 {
            return None;
        }
        let mut w = Work {
            shared: self,
            known: &known,
            uses,
            given: Vec::new(),
            edits: Edits::new(text),
            any: false,
            of: of.to_string(),
        };
        let mut keys: Vec<String> = w.uses.iter().map(|u| u.key.clone()).collect();
        keys.sort_unstable();
        keys.dedup();
        for key in keys {
            w.block(&item.block, &key);
        }
        if !w.any {
            return None;
        }
        let new = w.edits.rendered(&(0..text.len())).replace(".as_ref().cloned()", ".clone()");
        Some(without_unused(new, &known))
    }

    /// The enum of the object that a place holds in an `Rc`, and where that is, if it stays there. Or
    /// that of the object that the function is lent.
    fn object(&self, e: &Expr, known: &Names) -> Option<(String, String)> {
        let key = self.steady(e, known, 0)?;
        if let Some(ty) = known.given.get(&key) {
            let of = ty.trim_start_matches('&');
            return self.kinds.enums.contains_key(of).then(|| (of.to_string(), key));
        }
        let (_, name) = key.rsplit_once('.')?;
        Some((self.held.get(name)?.clone(), key))
    }

    /// The place, from what the function is given on, if it is the same one for all of the function.
    fn steady(&self, e: &Expr, known: &Names, depth: usize) -> Option<String> {
        if depth > 20 {
            return None;
        }
        let inside = |e: &Expr| self.steady(e, known, depth + 1);
        Some(match e {
            Expr::Paren(p) => inside(&p.expr)?,
            Expr::Reference(r) => inside(&r.expr)?,
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => inside(&u.expr)?,
            Expr::Path(p) => {
                let name = p.path.get_ident()?.to_string();
                if let Some(of) = known.place(&name, e) {
                    return inside(of);
                }
                (name == "self" || known.fixed.contains(&name)).then_some(name)?
            }
            Expr::Field(f) => {
                let syn::Member::Named(name) = &f.member else { return None };
                let name = name.to_string();
                if self.changed.contains(&name) {
                    return None;
                }
                format!("{}.{name}", inside(&f.base)?)
            }
            Expr::Index(i) => format!("{}[{}]", inside(&i.expr)?, inside(&i.index)?),
            Expr::MethodCall(c) if c.args.is_empty() => {
                let name = c.method.to_string();
                self.kinds.accessors.keys().any(|(_, n)| *n == name).then_some(())?;
                format!("{}.{name}()", inside(&c.receiver)?)
            }
            _ => return None,
        })
    }
}

/// The names of a function, and what they are of.
#[derive(Default)]
struct Names {
    /// Those that the code sees outside of functions that take one of the name themselves.
    all: HashSet<String>,
    /// Those that never get another value.
    fixed: HashSet<String>,
    /// What the function is given, with the types, and whether it gives something that is lent.
    given: HashMap<String, String>,
    lends: bool,
    /// Those of them that stand for a place, `let run = &self.runs[id];`, and where they do.
    stands_for: HashMap<String, Vec<(At, &'static Expr)>>,
    /// The functions that are written there, and the names that they take.
    closures: Vec<(At, HashSet<String>)>,
}

impl Names {
    fn of(item: &'static syn::ImplItemFn) -> Names {
        #[derive(Default)]
        struct All {
            names: Names,
            changes: HashSet<String>,
            hidden: Vec<HashSet<String>>,
            /// Where the block at hand ends.
            end: usize,
        }
        impl All {
            fn see(&mut self, name: String) {
                if !self.hidden.iter().any(|h| h.contains(&name)) {
                    self.names.all.insert(name);
                }
            }
        }
        impl Visit<'static> for All {
            fn visit_block(&mut self, b: &'static syn::Block) {
                let end = std::mem::replace(&mut self.end, at(b).end);
                visit::visit_block(self, b);
                self.end = end;
            }
            fn visit_pat_ident(&mut self, i: &'static syn::PatIdent) {
                let name = i.ident.to_string();
                if i.mutability.is_some() {
                    self.changes.insert(name.clone());
                }
                self.names.fixed.insert(name.clone());
                self.see(name);
            }
            fn visit_expr_path(&mut self, p: &'static syn::ExprPath) {
                p.path.get_ident().into_iter().for_each(|name| self.see(name.to_string()));
            }
            fn visit_macro(&mut self, m: &'static syn::Macro) {
                arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
            }
            fn visit_expr_closure(&mut self, c: &'static syn::ExprClosure) {
                let mut takes = HashSet::new();
                c.inputs.iter().for_each(|p| names_of(p, &mut takes));
                self.names.closures.push((at(c), takes.clone()));
                self.hidden.push(takes);
                visit::visit_expr_closure(self, c);
                self.hidden.pop();
            }
            fn visit_local(&mut self, l: &'static syn::Local) {
                if let (Pat::Ident(i), Some(syn::LocalInit { expr, diverge: None, .. })) = (&l.pat, &l.init)
                    && let Expr::Reference(r) = &**expr
                {
                    let of = self.names.stands_for.entry(i.ident.to_string()).or_default();
                    of.push((at(l).end..self.end, &r.expr));
                }
                visit::visit_local(self, l);
            }
        }
        let mut all = All::default();
        all.visit_impl_item_fn(item);
        all.names.fixed.retain(|name| !all.changes.contains(name));
        for input in &item.sig.inputs {
            if let syn::FnArg::Typed(t) = input
                && let Pat::Ident(i) = &*t.pat
            {
                let ty = t.ty.to_token_stream().to_string().replace(' ', "");
                all.names.given.insert(i.ident.to_string(), ty);
            }
        }
        all.names.lends = item.sig.output.to_token_stream().to_string().contains('&');
        all.names
    }

    /// The place that the name stands for where `e` is.
    fn place(&self, name: &str, e: &Expr) -> Option<&'static Expr> {
        let here = at(e).start;
        let of = self.stands_for.get(name)?.iter().filter(|(scope, _)| scope.contains(&here));
        of.max_by_key(|(scope, _)| scope.start).map(|(_, of)| *of)
    }
}

struct Work<'k, 't> {
    shared: &'k Shared<'k>,
    known: &'t Names,
    uses: Vec<Use<'k>>,
    /// The names that are new, each with where it is known.
    given: Vec<(At, String)>,
    edits: Edits<'t>,
    any: bool,
    of: String,
}

fn within(inner: &At, outer: &At) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

impl Work<'_, '_> {
    /// Takes the object at `key` apart in the block, or in those within it, where each part of the
    /// block needs it.
    fn block(&mut self, b: &'static syn::Block, key: &str) {
        let all = at(b);
        let inside: Vec<usize> = (0..self.uses.len())
            .filter(|i| self.uses[*i].key == key && within(&self.uses[*i].at, &all))
            .collect();
        if inside.len() < 2 {
            return;
        }
        for (i, s) in b.stmts.iter().enumerate() {
            let mut sure = Certain::default();
            sure.visit_stmt(s);
            let first = |u: &&usize| sure.0.contains(&self.uses[**u].at);
            let from = at(s).start;
            let checked = self.check(s, key);
            let named = inside.iter().find(first).is_some() || checked.is_some();
            if named {
                let later: Vec<usize> =
                    inside.iter().copied().filter(|u| self.uses[*u].at.start >= from).collect();
                if later.len() >= 2 && self.open(b, i, &later, checked).is_some() {
                    b.stmts[..i].iter().for_each(|s| self.nested(s, key));
                    return;
                }
                break;
            }
        }
        b.stmts.iter().for_each(|s| self.nested(s, key));
    }

    /// The same in the blocks of a statement.
    fn nested(&mut self, s: &'static Stmt, key: &str) {
        struct Blocks(Vec<&'static syn::Block>);
        impl Visit<'static> for Blocks {
            fn visit_block(&mut self, b: &'static syn::Block) {
                self.0.push(b);
            }
            fn visit_expr_closure(&mut self, _: &'static syn::ExprClosure) {}
        }
        let mut blocks = Blocks(Vec::new());
        blocks.visit_stmt(s);
        blocks.0.into_iter().for_each(|b| self.block(b, key));
    }

    /// `if !matches!(**order, Order::Timer { .. }) { panic!("..") }`: the kind that it wants.
    fn check(&self, s: &'static Stmt, key: &str) -> Option<String> {
        let Stmt::Expr(Expr::If(test), _) = s else { return None };
        let Expr::Unary(not) = &*test.cond else { return None };
        let Expr::Macro(m) = &*not.expr else { return None };
        if test.else_branch.is_some() || !only_fails(&test.then_branch) {
            return None;
        }
        let (e, pattern, None) = super::walk::tested(&m.mac)? else { return None };
        let (of, found) = self.shared.object(place(e), self.known)?;
        let pattern = self.shared.kinds.pattern(pattern, &of)?;
        let [alt] = &pattern.alts[..] else { return None };
        (found == key).then(|| alt.name.clone())
    }

    /// Takes the object apart before the statement `i` of the block, for the reads `later`.
    fn open(
        &mut self,
        b: &'static syn::Block,
        i: usize,
        later: &[usize],
        checked: Option<String>,
    ) -> Option<()> {
        let kinds = self.shared.kinds;
        let of = self.uses[later[0]].of.clone();
        let mut variants: Vec<String> = kinds.enums[&of].iter().map(|v| v.name.clone()).collect();
        variants.retain(|v| later.iter().all(|u| self.uses[*u].accessor.variants.contains(v)));
        variants.retain(|v| checked.as_ref().is_none_or(|c| c == v));
        let [variant] = &variants[..] else { return None };
        // Something that is always reached has to say which kind it is.
        let mut sure = Certain::default();
        sure.visit_stmt(&b.stmts[i]);
        let tells =
            |u: &usize| sure.0.contains(&self.uses[*u].at) && self.uses[*u].accessor.variants.len() == 1;
        if checked.is_none() && !later.iter().any(tells) {
            return None;
        }
        // What the object is found by is there before the statement, also before names for places.
        let names_place = |s: &Stmt| {
            matches!(s, Stmt::Local(syn::Local { pat: Pat::Ident(i), init: Some(syn::LocalInit { expr, .. }), .. })
                if matches!(&**expr, Expr::Reference(_)) && self.known.stands_for.contains_key(&i.ident.to_string()))
        };
        let i = i - b.stmts[..i].iter().rev().take_while(|s| names_place(s)).count();
        let from = at(&b.stmts[i]).start;
        let key = self.uses[later[0]].key.clone();
        let mut inner = HashSet::new();
        b.stmts[i..].iter().for_each(|s| pats(s, &mut inner));
        let there =
            |code: &str| !code.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| inner.contains(w));
        // As the code has it, for it can have a name for where the object is found that changes that.
        let first = later.iter().min_by_key(|u| self.uses[**u].at.start)?;
        let code = plain(self.uses[*first].found);
        let code = [code, key.clone()].into_iter().find(|c| there(c))?;
        // The names for its parts.
        let scope = from..at(b).end;
        let holder = self.holder(&key, &of, &scope)?;
        let mut names: Vec<(String, String)> = Vec::new();
        for u in later {
            let field = &self.uses[*u].accessor.field;
            if names.iter().any(|(f, _)| f == field) {
                continue;
            }
            if field.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            // A function that takes something of the name must not need this one.
            let taken = |name: &String| {
                let mut closures = self.known.closures.iter();
                self.taken(name, &scope)
                    || closures.any(|(all, takes)| {
                        takes.contains(name) && later.iter().any(|u| within(&self.uses[*u].at, all))
                    })
            };
            let name = [field.clone(), format!("{holder}_{field}")].into_iter().find(|n| !taken(n))?;
            names.push((field.clone(), name));
        }
        self.given.extend(names.iter().map(|(_, name)| (scope.clone(), name.clone())));
        let last = later.iter().map(|u| self.uses[*u].at.end).max()?;
        let mut binds: Vec<String> = Vec::new();
        for (field, ..) in &kinds.variant(&of, variant)?.fields {
            if let Some((_, name)) = names.iter().find(|(f, _)| f == field) {
                binds.push(if field == name { field.clone() } else { format!("{field}: {name}") });
            }
        }
        if binds.len() < kinds.variant(&of, variant)?.fields.len() {
            binds.push("..".into());
        }
        let binds = binds.join(", ");
        let subject = if self.known.given.contains_key(&key) {
            code
        } else if self.changes(&b.stmts[i..], last) {
            if self.known.lends {
                return None;
            }
            self.given.push((scope, holder.clone()));
            self.edits.put(from..from, format!("let {holder} = Rc::clone(&{code});\n"));
            format!("&*{holder}")
        } else {
            format!("&*{code}")
        };
        let kind = if of == self.of { "Self" } else { &of };
        self.edits.put(
            from..from,
            format!("let {kind}::{variant} {{ {binds} }} = {subject} else {{ unreachable!() }};\n"),
        );
        for u in later {
            let of = &self.uses[*u];
            let name = &names.iter().find(|(f, _)| *f == of.accessor.field)?.1;
            let how = of.accessor.how;
            let new = match &of.parent {
                Parent::Receiver(m) if !how.is_empty() && matches!(m.as_str(), "is_some" | "is_none") => {
                    name.clone()
                }
                _ if !how.is_empty() => format!("{name}.{how}()"),
                Parent::Shorthand => format!("{}: *{name}", of.accessor.field),
                parent => Function::used(name, of.accessor.copies, true, false, parent),
            };
            self.edits.put(of.at.clone(), new);
        }
        let key = key.clone();
        for s in &b.stmts[i..] {
            if self.check(s, &key).is_some_and(|c| c == *variant) {
                self.edits.without(at(s));
            }
        }
        self.any = true;
        Some(())
    }

    /// The name for the object while its parts are used.
    fn holder(&self, key: &str, of: &str, scope: &At) -> Option<String> {
        if self.known.given.contains_key(key) {
            return Some(key.to_string());
        }
        let field = key.rsplit('.').next()?.to_string();
        let own = [field, snake(of)];
        let vague = ["outer", "inner", "it", "value", "this"];
        own.into_iter().find(|n| !vague.contains(&n.as_str()) && !self.taken(n, scope))
    }

    /// Whether something in the scope has the name.
    fn taken(&self, name: &String, scope: &At) -> bool {
        let mut given = self.given.iter();
        self.known.all.contains(name)
            || given.any(|(at, n)| n == name && at.start < scope.end && scope.start < at.end)
    }

    /// Whether something before the place `last` can change what the function was given.
    fn changes(&self, stmts: &'static [Stmt], last: usize) -> bool {
        let mut found = false;
        let mut see = |e: &'static Expr, _: &Parent| {
            if at(e).start >= last || found {
                return;
            }
            let given = |e: &Expr| {
                self.shared
                    .steady(place(e), self.known, 0)
                    .is_none_or(|k| k.contains("self") || k.contains("world"))
            };
            found = match e {
                Expr::Assign(a) => !matches!(&*a.left, Expr::Path(_)) && given(&a.left),
                Expr::Binary(b) if is_assignment(&b.op) => {
                    !matches!(&*b.left, Expr::Path(_)) && given(&b.left)
                }
                Expr::Reference(r) => r.mutability.is_some() && given(&r.expr),
                Expr::MethodCall(c) => {
                    let name = c.method.to_string();
                    let looks = LOOKS.contains(&name.as_str())
                        || self.shared.kinds.looks.contains(&name)
                        || self.shared.kinds.accessors.keys().any(|(_, n)| *n == name);
                    !looks && roots(&c.receiver, self.known) || c.args.iter().any(whole)
                }
                Expr::Call(c) => c.args.iter().any(whole),
                _ => false,
            };
        };
        walk(&[Part::Stmts(stmts)], "", &mut see, &mut |_, _| {});
        found
    }
}

/// Whether the function hands on all that it was given itself.
fn whole(e: &Expr) -> bool {
    matches!(plain(e).as_str(), "self" | "world")
}

/// Whether the expression starts with what the function was given.
fn roots(e: &Expr, known: &Names) -> bool {
    match e {
        Expr::Field(f) => roots(&f.base, known),
        Expr::Index(i) => roots(&i.expr, known),
        Expr::MethodCall(c) => roots(&c.receiver, known),
        Expr::Paren(p) => roots(&p.expr, known),
        Expr::Reference(r) => roots(&r.expr, known),
        Expr::Unary(u) => roots(&u.expr, known),
        Expr::Path(p) => {
            let Some(name) = p.path.get_ident().map(ToString::to_string) else { return false };
            matches!(name.as_str(), "self" | "world") || known.stands_for.contains_key(&name)
        }
        _ => false,
    }
}

/// The names that the patterns of a statement give.
fn pats(s: &'static Stmt, out: &mut HashSet<String>) {
    struct Pats<'o>(&'o mut HashSet<String>);
    impl Visit<'static> for Pats<'_> {
        fn visit_pat(&mut self, p: &'static Pat) {
            names_of(p, self.0);
        }
    }
    Pats(out).visit_stmt(s);
}

/// The calls that are run whenever the statement is, by their places.
#[derive(Default)]
struct Certain(Vec<At>);

impl Visit<'static> for Certain {
    fn visit_expr(&mut self, e: &'static Expr) {
        match e {
            Expr::If(i) => self.visit_expr(&i.cond),
            Expr::While(w) => self.visit_expr(&w.cond),
            Expr::ForLoop(l) => self.visit_expr(&l.expr),
            Expr::Match(m) => self.visit_expr(&m.expr),
            Expr::Closure(_) => {}
            Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) => {
                self.visit_expr(&b.left);
            }
            Expr::MethodCall(_) => {
                self.0.push(at(e));
                visit::visit_expr(self, e);
            }
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_local(&mut self, l: &'static syn::Local) {
        if let Some(i) = &l.init {
            self.visit_expr(&i.expr);
        }
    }

    fn visit_macro(&mut self, m: &'static syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

/// The function without the names for places that nothing uses any more.
fn without_unused(text: String, known: &Names) -> String {
    let Ok(item) = syn::parse_str::<syn::ImplItemFn>(&text) else { return text };
    struct Lets<'n>(&'n Names, Vec<(At, syn::Ident)>);
    impl<'a> Visit<'a> for Lets<'_> {
        fn visit_local(&mut self, l: &'a syn::Local) {
            if let Pat::Ident(i) = &l.pat
                && self.0.stands_for.contains_key(&i.ident.to_string())
            {
                self.1.push((at(l), i.ident.clone()));
            }
            visit::visit_local(self, l);
        }
    }
    let mut lets = Lets(known, Vec::new());
    lets.visit_impl_item_fn(&item);
    let mut edits = Edits::new(&text);
    for (place, name) in lets.1 {
        if times(item.block.to_token_stream(), &name) == 1 {
            edits.without(place);
        }
    }
    edits.rendered(&(0..text.len()))
}
