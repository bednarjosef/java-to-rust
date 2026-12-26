//! Writes the program with the lists in their holder.

use super::{Function, Plan, is_world};
use crate::generate::edits::{Edits, at};
use crate::generate::ids::Pool;
use crate::generate::syntax::{Brackets, arguments, bare, is_name, type_name};
use crate::generate::types::{Scope, has_name, inside};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use syn::punctuated::Punctuated;
use syn::{Expr, Token};

struct Walk<'p, 'a> {
    plan: &'p Plan<'a>,
    edits: Edits<'a>,
    scope: Scope,
    /// The holders that the ids in locals are of.
    owners: HashMap<String, String>,
    /// What stands for all that is shared.
    world: &'static str,
    /// The function is one of the holder's, or becomes one.
    own: bool,
    /// The name of the holder in one that becomes one.
    owner: Option<String>,
    /// The function makes the holder: there is none yet, and its lists are locals.
    makes: bool,
    /// How many objects such a function adds on the way, and where.
    objects: usize,
    placed: Vec<usize>,
    /// The functions that added these, and all that are still called.
    added: HashSet<String>,
    called: HashSet<String>,
    lost: bool,
}

/// The program, if each of the ids in it is of a holder that is known there.
pub fn written(plan: &Plan) -> Option<String> {
    let mut walk = Walk {
        plan,
        edits: Edits::new(plan.text),
        scope: Scope::new(),
        owners: HashMap::new(),
        world: "world",
        own: false,
        owner: None,
        makes: false,
        objects: 0,
        placed: Vec::new(),
        added: HashSet::new(),
        called: HashSet::new(),
        lost: false,
    };
    let mut functions: Vec<&Function> = plan.functions.values().collect();
    functions.sort_by_key(|f| at(f.block).start);
    functions.into_iter().for_each(|f| walk.function(f));
    let out = walk.items();
    out.filter(|_| !walk.lost)
}

fn stripped(e: &Expr) -> &Expr {
    match e {
        Expr::Reference(r) => stripped(&r.expr),
        Expr::Paren(p) => stripped(&p.expr),
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => stripped(&u.expr),
        _ => e,
    }
}

impl<'p, 'a> Walk<'p, 'a> {
    /// What the holder's list is called there: a field of the holder's of that name has another.
    fn field_types(&self) -> Vec<String> {
        self.plan.lists.iter().map(|l| format!("{}: Vec<{}>", l.name, l.of)).collect()
    }

    fn items(&mut self) -> Option<String> {
        let plan = self.plan;
        let world = plan.file.items.iter().find_map(|i| match i {
            syn::Item::Struct(s) if s.ident == "World" => Some(s),
            _ => None,
        })?;
        let syn::Fields::Named(fields) = &world.fields else { return None };
        let is_list = |f: &syn::Field| f.ident.as_ref().is_some_and(|n| plan.is_list(&n.to_string()));
        let left: Vec<String> =
            fields.named.iter().filter(|f| !is_list(f)).map(|f| plan.text[at(f)].to_string()).collect();
        let gone = left.is_empty();
        self.edits.instead(fields.brace_token.span.inside(), format!("\n{},\n", left.join(",\n")));
        let mut moved = Vec::new();
        let mut parts: Vec<(Option<String>, String)> = Vec::new();
        for item in &plan.file.items {
            match item {
                syn::Item::Struct(s) if s.ident == "World" && gone => continue,
                syn::Item::Struct(s) if s.ident == plan.class => {
                    for f in &s.fields {
                        if let Some(name) = &f.ident
                            && let Some(new) = plan.renamed.get(&name.to_string())
                        {
                            self.edits.put(at(name), new);
                        }
                    }
                    let syn::Fields::Named(f) = &s.fields else { return None };
                    let end = f.brace_token.span.inside().end;
                    let comma = if f.named.empty_or_trailing() { "" } else { ",\n" };
                    self.edits.put(end..end, format!("{comma}{},\n", self.field_types().join(",\n")));
                }
                syn::Item::Impl(i) if i.trait_.is_none() => {
                    let of = type_name(&i.self_ty).unwrap_or_default();
                    if of == "World" {
                        let mut stay = Vec::new();
                        for f in &i.items {
                            if matches!(f, syn::ImplItem::Fn(f) if self.written_out(&f.sig.ident)) {
                                continue;
                            }
                            let moves = match f {
                                syn::ImplItem::Fn(f) => {
                                    let key = (of.clone(), f.sig.ident.to_string());
                                    plan.functions.get(&key).is_some_and(|f| plan.moves(f))
                                }
                                _ => false,
                            };
                            let to = if moves { &mut moved } else { &mut stay };
                            to.push(self.edits.rendered(&at(f)));
                        }
                        if !stay.is_empty() {
                            parts.push((None, format!("impl World {{\n{}\n}}", stay.join("\n\n"))));
                        }
                        continue;
                    }
                    parts.push((Some(of), self.edits.rendered(&at(item))));
                    continue;
                }
                _ => {}
            }
            let of = match item {
                syn::Item::Struct(s) => Some(s.ident.to_string()),
                _ => None,
            };
            parts.push((of, self.edits.rendered(&at(item))));
        }
        // What becomes a function of the holder's comes after its own.
        if !moved.is_empty() {
            let last = parts.iter().rposition(|(of, _)| of.as_ref() == Some(&plan.class))?;
            let block = format!("impl {} {{\n{}\n}}", plan.class, moved.join("\n\n"));
            parts.insert(last + 1, (None, block));
        }
        let mut out = String::new();
        for (_, part) in parts {
            out.push_str(&part);
            out.push_str(if part.starts_with("use ") { "\n" } else { "\n\n" });
        }
        Some(out)
    }

    fn function(&mut self, f: &'p Function<'a>) {
        let plan = self.plan;
        let moves = plan.moves(f);
        self.scope = plan.types.parameters(plan.text, &f.of, f.sig);
        self.owners.clear();
        self.world = if f.of == "World" && f.sig.receiver().is_some() { "self" } else { "world" };
        self.own = moves || f.of == plan.class && f.sig.receiver().is_some();
        self.owner = None;
        self.makes = plan.makes(f);
        let mut left = Vec::new();
        let typed = f.sig.inputs.iter().filter(|p| matches!(p, syn::FnArg::Typed(_)));
        for (i, p) in typed.enumerate() {
            let syn::FnArg::Typed(t) = p else { continue };
            if moves && f.owner.is_some_and(|(o, _)| o == i) {
                let syn::Pat::Ident(name) = &*t.pat else { return self.lost = true };
                self.owner = Some(name.ident.to_string());
            } else if f.world.is_none() || f.needs || !is_world(&pattern(&t.pat), "world") {
                left.push(plan.text[at(p)].to_string());
            }
        }
        if self.makes {
            let new = ("new", plan.class.clone());
            self.lost |= plan.functions.contains_key(&(new.1, new.0.to_string()));
            self.edits.put(at(&f.sig.ident), new.0);
            if let syn::ReturnType::Type(_, ty) = &f.sig.output {
                self.edits.put(at(ty), "Self");
            }
            let start = f.block.brace_token.span.inside().start;
            let lists = plan.lists.iter().map(|l| format!("\nlet mut {} = Vec::new();", l.name));
            self.edits.put(start..start, lists.collect::<String>());
        } else if let Some(receiver) = f.sig.receiver() {
            let changes = moves && f.owner.is_some_and(|(_, changes)| changes)
                || f.of == plan.class && f.world == Some(true) && !f.needs;
            let mut own = plan.text[at(receiver)].to_string();
            if changes && receiver.mutability.is_none() {
                self.lost |= !own.starts_with('&');
                own = own.replacen("self", "mut self", 1);
            }
            // What was lent of all that is shared is lent of the holder now.
            let gone = f.sig.inputs.last().filter(|_| f.world.is_some() && !f.needs);
            if let Some(syn::FnArg::Typed(t)) = gone
                && let syn::Type::Reference(r) = &*t.ty
                && let (Some(lifetime), None) = (&r.lifetime, receiver.lifetime())
            {
                own = own.replacen('&', &format!("&{lifetime} "), 1);
            }
            left.insert(0, own);
        }
        if let Some(new) = plan.name(&(f.of.clone(), f.sig.ident.to_string())) {
            self.edits.put(at(&f.sig.ident), new);
        }
        self.edits.instead(f.sig.paren_token.span.inside(), left.join(", "));
        self.visit_block(f.block);
    }

    /// Whether the expression is the holder that the function is of.
    fn is_self(&self, e: &Expr) -> bool {
        match (&self.owner, stripped(e)) {
            (Some(owner), e) => is_name(e, owner),
            (None, e) => self.own && self.world == "world" && is_name(e, "self"),
        }
    }

    fn is_holder(&self, e: &Expr) -> bool {
        let ty = self.plan.types.of(e, &self.scope);
        self.plan.is_holder(ty.as_deref())
    }

    /// The holder that has the ids in what an expression gives, as it is written where it stands.
    fn owner_of(&self, e: &Expr) -> Option<String> {
        if self.own && !self.others(e) {
            return Some("self".to_string());
        }
        match e {
            Expr::Path(p) => self.owners.get(&p.path.get_ident()?.to_string()).cloned(),
            Expr::Paren(p) => self.owner_of(&p.expr),
            Expr::Reference(r) => self.owner_of(&r.expr),
            Expr::Unary(u) => self.owner_of(&u.expr),
            Expr::Try(t) => self.owner_of(&t.expr),
            Expr::Field(f) if self.is_holder(&f.base) => Some(self.edits.rendered(&at(stripped(&f.base)))),
            Expr::Field(f) => self.owner_of(&f.base),
            Expr::Index(i) if self.list(&i.expr).is_some() => self.owner_of(&i.index),
            Expr::Index(i) => self.owner_of(&i.expr),
            Expr::Call(c) => c.args.iter().find_map(|a| self.owner_of(a)),
            Expr::MethodCall(c) => {
                if let Some(key) = self.plan.called(e, self.world, &self.scope) {
                    let f = &self.plan.functions[&key];
                    let on = if self.plan.moves(f) {
                        match f.owner {
                            Some((i, _)) => c.args.get(i)?,
                            None => return c.args.iter().find_map(|a| self.owner_of(a)),
                        }
                    } else {
                        &c.receiver
                    };
                    return Some(self.edits.rendered(&at(stripped(on))));
                }
                self.owner_of(&c.receiver)
            }
            _ => None,
        }
    }

    /// Whether something in the expression belongs to another holder.
    fn others(&self, e: &Expr) -> bool {
        struct Others<'w, 'p, 'a>(&'w Walk<'p, 'a>, bool);
        impl<'e> Visit<'e> for Others<'_, '_, '_> {
            fn visit_expr(&mut self, e: &'e Expr) {
                self.1 |= self.0.is_holder(e) && !self.0.is_self(e);
                self.1 |= matches!(e, Expr::Path(p) if p.path.get_ident()
                    .is_some_and(|n| self.0.owners.get(&n.to_string()).is_some_and(|o| o != "self")));
                visit::visit_expr(self, e);
            }
        }
        let mut others = Others(self, false);
        others.visit_expr(e);
        others.1
    }

    /// The list that `world.nodes` is, if it goes to the holder.
    fn list(&self, e: &Expr) -> Option<String> {
        let Expr::Field(f) = bare(e) else { return None };
        let syn::Member::Named(name) = &f.member else { return None };
        let name = name.to_string();
        (is_name(&f.base, self.world) && self.plan.is_list(&name)).then_some(name)
    }

    /// The arguments of a call, but for some.
    fn arguments(
        &mut self,
        args: &'a Punctuated<Expr, Token![,]>,
        inside: crate::generate::edits::At,
        gone: &[usize],
    ) {
        let left = |i: &usize| !gone.contains(i);
        args.iter().enumerate().filter(|(i, _)| left(i)).for_each(|(_, a)| self.visit_expr(a));
        if !gone.is_empty() {
            let left = args.iter().enumerate().filter(|(i, _)| left(i));
            let left: Vec<String> = left.map(|(_, a)| self.edits.rendered(&at(a))).collect();
            self.edits.instead(inside, left.join(", "));
        }
    }

    /// Whether the ids that a call is given are of one holder.
    fn same(&mut self, f: &Function, args: &'a Punctuated<Expr, Token![,]>, owner: &str) {
        let typed = f.sig.inputs.iter().filter_map(|p| match p {
            syn::FnArg::Typed(t) => Some(&*t.ty),
            syn::FnArg::Receiver(_) => None,
        });
        for (ty, a) in typed.zip(args) {
            if self.plan.has_ids(&self.plan.text[at(ty)]) && !is_none(a) {
                self.lost |= self.owner_of(a).as_deref() != Some(owner);
            }
        }
    }

    /// Puts the objects into their lists that a statement adds on its way, before it:
    /// `Parser { state: Some(self.add_start()) }`.
    fn first_objects(&mut self, s: &'a syn::Stmt) {
        let mut all = Vec::new();
        match s {
            // The statement is about nothing else.
            syn::Stmt::Local(l)
                if l.init.as_ref().is_some_and(|i| self.plan.added(&i.expr, "self").is_some()) => {}
            syn::Stmt::Local(l) => l.init.iter().for_each(|i| on_the_way(&i.expr, "self", &mut all)),
            syn::Stmt::Expr(e, _) => on_the_way(e, "self", &mut all),
            _ => {}
        }
        let mut first = String::new();
        for e in all {
            let Some((list, object)) = self.plan.added(e, "self") else { continue };
            let Some(pool) = self.plan.lists.iter().find(|l| l.name == list) else { continue };
            self.objects += 1;
            let name = format!("{}{}", crate::generate::snake(&pool.of), self.objects);
            first.push_str(&format!("let {name} = {}({list}.len());\n{list}.push({object});\n", pool.id));
            self.edits.instead(at(e), name);
            self.place(e);
        }
        let start = at(s).start;
        self.edits.put(start..start, first);
    }

    /// Takes note of a call whose object is written out.
    fn place(&mut self, e: &Expr) {
        self.placed.push(at(e).start);
        if let Expr::MethodCall(c) = e {
            self.added.insert(c.method.to_string());
        }
    }

    /// Whether the function of what is shared only adds an object, and does so nowhere any more: where
    /// it did, the object is written out.
    fn written_out(&self, name: &syn::Ident) -> bool {
        self.added.contains(&name.to_string()) && !self.called.contains(&name.to_string())
    }

    /// The objects that the literal of a holder adds, by list: they are the first in there, so that
    /// their ids are known. `Parser { state: Some(ProductionId(0)), productions: vec![Production::Start] }`
    fn first_of(&mut self, s: &'a syn::ExprStruct) -> HashMap<String, Vec<String>> {
        let mut all = Vec::new();
        s.fields.iter().for_each(|f| on_the_way(&f.expr, self.world, &mut all));
        let mut first: HashMap<String, Vec<String>> = HashMap::new();
        for e in all {
            let Some((list, object)) = self.plan.added(e, self.world) else { continue };
            let Some(pool) = self.plan.lists.iter().find(|l| l.name == list) else { continue };
            if let Expr::MethodCall(c) = e {
                self.lost |= c.args.iter().any(|a| self.owner_of(a).is_some());
            }
            let objects = first.entry(list).or_default();
            self.edits.instead(at(e), format!("{}({})", pool.id, objects.len()));
            self.place(e);
            objects.push(object);
        }
        first
    }

    fn call(&mut self, e: &'a Expr) -> bool {
        if self.placed.contains(&at(e).start) && self.plan.added(e, self.world).is_some() {
            return true;
        }
        let plan = self.plan;
        let (receiver, args, paren) = match e {
            Expr::MethodCall(c) => (Some(&*c.receiver), &c.args, &c.paren_token),
            Expr::Call(c) => (None, &c.args, &c.paren_token),
            _ => return false,
        };
        let Some(key) = plan.called(e, self.world, &self.scope) else { return false };
        let f = &plan.functions[&key];
        if f.of == "World" {
            self.called.insert(key.1.clone());
        }
        if self.makes && !plan.makes(f) {
            // Only what adds an object is written out, see `visit_local`.
            return self.lose();
        }
        if plan.makes(f) {
            let Some(receiver) = receiver else { return self.lose() };
            let Expr::MethodCall(c) = e else { return self.lose() };
            self.edits.put(at(receiver).start..at(&c.method).end, format!("{}::new", plan.class));
            self.arguments(args, paren.span.inside(), &[]);
            return true;
        }
        let last = args.len().wrapping_sub(1);
        let mut gone = Vec::new();
        if f.world.is_some() && !f.needs {
            gone.push(last);
        }
        if plan.moves(f) {
            // It is called on what is shared.
            let Some(receiver) = receiver else { return self.lose() };
            let owner = match f.owner {
                Some((i, _)) => {
                    gone.push(i);
                    let owner = stripped(&args[i]);
                    if self.is_self(owner) { "self".to_string() } else { self.edits.rendered(&at(owner)) }
                }
                None => {
                    let named = args.iter().find_map(|a| self.owner_of(a));
                    match named {
                        _ if self.own && named.is_none() => "self".to_string(),
                        Some(owner) => owner,
                        None => return self.lose(),
                    }
                }
            };
            self.same(f, args, &owner);
            self.edits.put(at(receiver), owner);
            if let (Some(new), Expr::MethodCall(c)) = (plan.name(&key), e) {
                self.edits.put(at(&c.method), new);
            }
        } else if f.of == plan.class && f.ids {
            let Some(receiver) = receiver else { return self.lose() };
            let own = self.is_self(receiver);
            let owner = if own { "self".to_string() } else { self.edits.rendered(&at(stripped(receiver))) };
            self.same(f, args, &owner);
            self.visit_expr(receiver);
        } else {
            match (receiver, e) {
                (Some(receiver), _) => self.visit_expr(receiver),
                (None, Expr::Call(c)) => self.visit_expr(&c.func),
                _ => {}
            }
        }
        self.arguments(args, paren.span.inside(), &gone);
        true
    }

    fn lose(&mut self) -> bool {
        self.lost = true;
        true
    }

    /// Names what has ids of a holder's in it.
    fn owned(&mut self, pat: &syn::Pat, owner: Option<String>) {
        struct Names(Vec<String>);
        impl Visit<'_> for Names {
            fn visit_pat_ident(&mut self, p: &syn::PatIdent) {
                self.0.push(p.ident.to_string());
            }
        }
        let mut names = Names(Vec::new());
        names.visit_pat(pat);
        for name in names.0 {
            match &owner {
                Some(owner) => self.owners.insert(name, owner.clone()),
                None => self.owners.remove(&name),
            };
        }
    }

    fn bind(&mut self, pat: &syn::Pat, value: Option<&Expr>, ty: Option<String>) {
        let owner = value.and_then(|e| self.owner_of(e));
        self.owned(pat, owner);
        self.plan.types.bind(pat, ty.as_deref(), &mut self.scope);
    }

    /// Whether the statement is `world.nodes.truncate(0);`, for a list that is gone.
    fn clears(&self, s: &syn::Stmt) -> bool {
        let syn::Stmt::Expr(Expr::MethodCall(c), Some(_)) = s else { return false };
        (c.method == "clear" || c.method == "truncate") && self.list(&c.receiver).is_some()
    }

    /// The literal of what is shared, without the lists: whether there is nothing left of it.
    fn literal(&mut self, s: &'a syn::ExprStruct) -> bool {
        let is_list = |f: &syn::FieldValue| matches!(&f.member, syn::Member::Named(n) if self.plan.is_list(&n.to_string()));
        let left: Vec<String> =
            s.fields.iter().filter(|f| !is_list(f)).map(|f| self.plan.text[at(f)].to_string()).collect();
        let empty = left.is_empty();
        self.edits.instead(s.brace_token.span.inside(), format!(" {} ", left.join(", ")));
        empty
    }
}

/// The calls that an expression makes in any case, one after the other.
fn on_the_way<'e>(e: &'e Expr, world: &str, out: &mut Vec<&'e Expr>) {
    match e {
        Expr::MethodCall(c) if is_name(&c.receiver, world) => out.push(e),
        Expr::Struct(s) => s.fields.iter().for_each(|f| on_the_way(&f.expr, world, out)),
        Expr::Call(c) => c.args.iter().for_each(|a| on_the_way(a, world, out)),
        Expr::Paren(p) => on_the_way(&p.expr, world, out),
        Expr::Tuple(t) => t.elems.iter().for_each(|a| on_the_way(a, world, out)),
        _ => {}
    }
}

fn is_none(e: &Expr) -> bool {
    matches!(e, Expr::Path(p) if p.path.is_ident("None"))
}

fn pattern(p: &syn::Pat) -> Expr {
    let name = match p {
        syn::Pat::Ident(i) => i.ident.clone(),
        _ => return syn::parse_quote!(_),
    };
    syn::parse_quote!(#name)
}

impl<'a> Visit<'a> for Walk<'_, 'a> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        let (scope, owners) = (self.scope.clone(), self.owners.clone());
        for s in &b.stmts {
            if self.clears(s) {
                self.edits.without(at(s));
                continue;
            }
            if let syn::Stmt::Local(l) = s
                && let Some(init) = &l.init
                && let Expr::Struct(w) = stripped(&init.expr)
                && w.path.is_ident("World")
            {
                if self.literal(w) {
                    self.edits.without(at(s));
                }
                self.plan.types.bind(&l.pat, Some("World"), &mut self.scope);
                continue;
            }
            if self.makes {
                self.first_objects(s);
            }
            self.visit_stmt(s);
        }
        (self.scope, self.owners) = (scope, owners);
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        if self.makes
            && let Some(init) = &l.init
            && let syn::Pat::Ident(name) = &l.pat
            && let Some((list, object)) = self.plan.added(&init.expr, "self")
        {
            let id = self.plan.lists.iter().find(|l| l.name == list).map_or("", |l| &l.id);
            let line = format!("let {} = {id}({list}.len());\n{list}.push({object});", name.ident);
            self.edits.instead(at(l), line);
            self.place(&init.expr);
            self.bind(&l.pat, Some(&init.expr), None);
            return;
        }
        if let Some(init) = &l.init {
            self.visit_expr(&init.expr);
            if let Some((_, other)) = &init.diverge {
                self.visit_expr(other);
            }
        }
        let value = l.init.as_ref().map(|i| &*i.expr);
        let ty = match &l.pat {
            syn::Pat::Type(t) => Some(self.plan.text[at(&*t.ty)].to_string()),
            _ => value.and_then(|e| self.plan.types.of(e, &self.scope)),
        };
        self.bind(&l.pat, value, ty);
    }

    fn visit_expr_let(&mut self, l: &'a syn::ExprLet) {
        self.visit_expr(&l.expr);
        let ty = self.plan.types.of(&l.expr, &self.scope);
        self.bind(&l.pat, Some(&l.expr), ty);
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        let (scope, owners) = (self.scope.clone(), self.owners.clone());
        self.visit_expr(&i.cond);
        self.visit_block(&i.then_branch);
        (self.scope, self.owners) = (scope, owners);
        if let Some((_, other)) = &i.else_branch {
            self.visit_expr(other);
        }
    }

    fn visit_expr_while(&mut self, w: &'a syn::ExprWhile) {
        let (scope, owners) = (self.scope.clone(), self.owners.clone());
        self.visit_expr(&w.cond);
        self.visit_block(&w.body);
        (self.scope, self.owners) = (scope, owners);
    }

    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        self.visit_expr(&l.expr);
        let (scope, owners) = (self.scope.clone(), self.owners.clone());
        let ty = self.plan.types.of(&l.expr, &self.scope);
        self.bind(&l.pat, Some(&l.expr), ty.as_deref().and_then(inside).map(str::to_string));
        self.visit_block(&l.body);
        (self.scope, self.owners) = (scope, owners);
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        self.plan.types.bind(&a.pat, None, &mut self.scope);
        visit::visit_arm(self, a);
    }

    fn visit_expr_match(&mut self, m: &'a syn::ExprMatch) {
        self.visit_expr(&m.expr);
        let ty = self.plan.types.of(&m.expr, &self.scope);
        for a in &m.arms {
            let (scope, owners) = (self.scope.clone(), self.owners.clone());
            self.bind(&a.pat, Some(&m.expr), ty.clone());
            if let Some((_, guard)) = &a.guard {
                self.visit_expr(guard);
            }
            self.visit_expr(&a.body);
            (self.scope, self.owners) = (scope, owners);
        }
    }

    fn visit_expr_assign(&mut self, a: &'a syn::ExprAssign) {
        if !self.own
            && let Expr::Field(f) = &*a.left
            && self.is_holder(&f.base)
            && let Some(ty) = self.plan.types.of(&a.left, &self.scope)
            && self.plan.has_ids(&ty)
            && !is_none(&a.right)
        {
            self.lost |= self.owner_of(&a.right) != self.owner_of(&a.left);
        }
        if let Expr::Path(p) = &*a.left
            && let Some(name) = p.path.get_ident()
            && !is_none(&a.right)
        {
            // From here on, another holder's.
            let owner = self.owner_of(&a.right);
            let known = self.owners.get(&name.to_string()).cloned();
            self.lost |= known.is_some() && owner != known && !self.own;
            if let Some(owner) = owner {
                self.owners.insert(name.to_string(), owner);
            }
        }
        visit::visit_expr_assign(self, a);
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        if let Expr::MethodCall(c) = e {
            // What a function without a name is given is of what it is called on.
            for a in &c.args {
                if let Expr::Closure(f) = a {
                    let ty = self.plan.types.of(&c.receiver, &self.scope);
                    let ty = ty.as_deref().and_then(inside).map(str::to_string);
                    f.inputs.iter().for_each(|p| self.bind(p, Some(&c.receiver), ty.clone()));
                }
            }
        }
        if self.call(e) {
            return;
        }
        if self.owner.is_some() && self.is_self(e) {
            // The holder where it is given to something else.
            self.edits.put(at(e), "self");
            return;
        }
        visit::visit_expr(self, e);
    }

    fn visit_expr_index(&mut self, i: &'a syn::ExprIndex) {
        if self.list(&i.expr).is_some() {
            let owner = self.owner_of(&i.index);
            let owner = if self.own && owner.is_none() { Some("self".to_string()) } else { owner };
            let Expr::Field(f) = bare(&i.expr) else { return };
            match owner {
                Some(owner) if self.makes => {
                    self.lost |= owner != "self";
                    self.edits.put(at(f), &self.plan.text[at(&f.member)]);
                }
                Some(owner) => self.edits.put(at(&f.base), owner),
                None => self.lost = true,
            }
            self.visit_expr(&i.index);
            return;
        }
        visit::visit_expr_index(self, i);
    }

    fn visit_expr_field(&mut self, f: &'a syn::ExprField) {
        if is_name(&f.base, self.world)
            && matches!(&f.member, syn::Member::Named(n) if self.plan.is_list(&n.to_string()))
        {
            // The whole list.
            self.lost |= !self.own || self.makes;
            self.edits.put(at(&f.base), "self");
            return;
        }
        let holder = self.is_holder(&f.base);
        if let syn::Member::Named(name) = &f.member
            && let Some(new) = self.plan.renamed.get(&name.to_string())
        {
            if holder {
                self.edits.put(at(name), new);
            } else {
                self.lost |= self.plan.types.of(&f.base, &self.scope).is_none();
            }
        }
        if holder && self.own && !self.is_self(&f.base) {
            let ty = self.plan.types.of(&Expr::Field(syn::parse_quote!(#f)), &self.scope);
            self.lost |= ty.is_none_or(|ty| self.plan.has_ids(&ty));
        }
        self.visit_expr(&f.base);
    }

    fn visit_expr_struct(&mut self, s: &'a syn::ExprStruct) {
        let own = self.scope.get("self").is_some_and(|of| *of == self.plan.class);
        let made = s.path.is_ident(&self.plan.class) || s.path.is_ident("Self") && own;
        if made && s.rest.is_none() {
            for f in &s.fields {
                if let syn::Member::Named(name) = &f.member
                    && let Some(new) = self.plan.renamed.get(&name.to_string())
                {
                    let value = if f.colon_token.is_none() { format!("{new}: {name}") } else { new.clone() };
                    self.edits.put(at(name), value);
                }
            }
            let end = s.brace_token.span.inside().end;
            let comma = if s.fields.empty_or_trailing() { "" } else { ", " };
            let mut first = if self.makes { HashMap::new() } else { self.first_of(s) };
            let filled = |l: &&Pool| match first.remove(&l.name) {
                _ if self.makes => l.name.clone(),
                Some(objects) => format!("{}: vec![{}]", l.name, objects.join(", ")),
                None => format!("{}: Vec::new()", l.name),
            };
            let lists: Vec<String> = self.plan.lists.iter().map(filled).collect();
            self.edits.put(end..end, format!("{comma}{} ", lists.join(", ")));
        }
        visit::visit_expr_struct(self, s);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(args) => args.into_iter().for_each(|a| self.visit_expr(a)),
            None => self.lost |= has_name(&self.plan.text[at(&m.tokens)], self.world),
        }
    }
}
