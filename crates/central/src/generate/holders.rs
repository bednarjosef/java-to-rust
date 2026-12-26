//! A list, a tree or a cache holds its nodes itself: what the program shares needs no part in what
//! only one kind of object knows of.
//!
//! The nodes of such a holder are found by their ids in a list, which stands among what all of the
//! program shares. If no other kind of object, and no function outside, has any of these ids but from
//! one holder that it names, then the list is a field of the holder: `cache.put(1, 100)` for
//! `world.put(&mut cache, 1, 100)`.

mod walk;

use super::edits::at;
use super::ids::Pool;
use super::syntax::{all_fields, all_functions, arguments, is_name, parsed, takes_world, type_name};
use super::types::{Scope, Types, bare_type, has_name};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use syn::Expr;

/// The program with one of its types holding what only it knows of, and the type's name.
pub fn held(text: &str, pools: &[Pool], refused: &HashSet<String>) -> Option<(String, String)> {
    let file = parsed(text)?;
    let types = Types::new(text, &file);
    // Those that are held already are gone from what is shared.
    let shared = |p: &&Pool| types.field("World", &p.name).is_some();
    let pools: Vec<Pool> = pools.iter().filter(shared).cloned().collect();
    let pools = &pools;
    let holders = file.items.iter().filter_map(|i| match i {
        syn::Item::Struct(s) if s.generics.params.is_empty() => Some(s.ident.to_string()),
        _ => None,
    });
    let known = known_ids(&file, text, pools);
    for class in holders {
        if refused.contains(&class)
            || class == "World"
            || pools.iter().any(|p| p.of == class || p.id == class)
        {
            continue;
        }
        let lists = lists_of(&known, &class);
        // Its objects are not copied, as their nodes would be with them.
        if lists.is_empty() || copied(&file, text, &class) {
            continue;
        }
        let Some(plan) = Plan::new(text, &file, &types, class.clone(), lists) else { continue };
        if let Some(new) = walk::written(&plan) {
            return Some((new, class));
        }
    }
    None
}

/// Whether objects of the class can be copied.
fn copied(file: &syn::File, text: &str, class: &str) -> bool {
    file.items.iter().any(|i| match i {
        syn::Item::Struct(s) if s.ident == class => s.attrs.iter().any(|a| has_name(&text[at(a)], "Clone")),
        _ => false,
    })
}

/// The lists that the fields of each type have ids of.
fn known_ids<'a>(file: &syn::File, text: &str, pools: &'a [Pool]) -> HashMap<String, Vec<&'a Pool>> {
    let mut knows: HashMap<String, Vec<&Pool>> = HashMap::new();
    for (of, fields) in all_fields(file) {
        let of = of.split("::").next().unwrap_or(&of).to_string();
        let words = |f: &syn::Field| text[at(&f.ty)].split(|c: char| !c.is_alphanumeric() && c != '_');
        let words: HashSet<&str> = fields.iter().flat_map(words).collect();
        knows.entry(of).or_default().extend(pools.iter().filter(|p| words.contains(p.id.as_str())));
    }
    knows
}

/// The lists that a type could hold: those whose ids are in its fields, or in those of such objects,
/// and nowhere else.
fn lists_of<'a>(knows: &HashMap<String, Vec<&'a Pool>>, class: &str) -> Vec<&'a Pool> {
    let mut lists: Vec<&Pool> = Vec::new();
    let mut left = vec![class];
    while let Some(of) = left.pop() {
        for p in knows.get(of).into_iter().flatten() {
            if !lists.iter().any(|l| l.id == p.id) {
                lists.push(p);
                left.push(&p.of);
            }
        }
    }
    loop {
        let own = |of: &str| of == class || lists.iter().any(|l| l.of == of);
        let known: HashSet<&str> = knows
            .iter()
            .filter(|(of, _)| !own(of))
            .flat_map(|(_, ids)| ids.iter().map(|p| p.id.as_str()))
            .collect();
        let before = lists.len();
        lists.retain(|l| !known.contains(l.id.as_str()));
        if lists.len() == before {
            return lists;
        }
    }
}

/// A function of the program's, by the type whose `impl` it is in, and its name.
type Key = (String, String);

struct Function<'a> {
    of: String,
    of_trait: bool,
    sig: &'a syn::Signature,
    block: &'a syn::Block,
    /// It is given what is shared as its last argument, and changes it.
    world: Option<bool>,
    /// The parameter that is the holder, and whether that is changed.
    owner: Option<(usize, bool)>,
    /// It uses something else of what is shared.
    needs: bool,
    /// Ids of the holder's are in what it is given, or in what it gives.
    ids: bool,
}

struct Plan<'a> {
    text: &'a str,
    file: &'a syn::File,
    types: &'a Types,
    class: String,
    lists: Vec<&'a Pool>,
    functions: HashMap<Key, Function<'a>>,
    /// The holder's own fields that have other names now.
    renamed: HashMap<String, String>,
    /// The functions that have other names in the holder: it has one of that name for itself.
    names: HashMap<Key, String>,
}

impl<'a> Plan<'a> {
    fn new(
        text: &'a str,
        file: &'a syn::File,
        types: &'a Types,
        class: String,
        lists: Vec<&'a Pool>,
    ) -> Option<Plan<'a>> {
        let mut functions = HashMap::new();
        for (of, of_trait, sig, block) in all_functions(file) {
            let params = sig.inputs.iter().filter_map(|p| match p {
                syn::FnArg::Typed(t) => Some(&*t.ty),
                syn::FnArg::Receiver(_) => None,
            });
            let owners: Vec<(usize, bool)> = params
                .enumerate()
                .filter_map(|(i, ty)| match ty {
                    syn::Type::Reference(r) if type_name(&r.elem).is_some_and(|n| n == class) => {
                        Some((i, r.mutability.is_some()))
                    }
                    _ => None,
                })
                .collect();
            let shares = of == "World" && sig.receiver().is_some();
            let owner = if shares && owners.len() == 1 { Some(owners[0]) } else { None };
            let named = |ty: &str| lists.iter().any(|l| has_name(ty, &l.id));
            let ids = named(&text[at(&sig.inputs)]) || named(&text[at(&sig.output)]);
            let world = takes_world(sig.inputs.last()).map(|(changes, _)| changes);
            let of_trait = of_trait || lists.iter().any(|l| l.id == of);
            let key = (of.clone(), sig.ident.to_string());
            functions.insert(key, Function { of, of_trait, sig, block, world, owner, needs: false, ids });
        }
        let mut plan = Plan {
            text,
            file,
            types,
            class,
            lists,
            functions,
            renamed: HashMap::new(),
            names: HashMap::new(),
        };
        plan.work_out();
        let strange =
            plan.functions.values().any(|f| f.ids && (f.of_trait || !(f.of == plan.class || plan.moves(f))));
        if strange {
            return None;
        }
        let own = |name: &str| types.field(&plan.class, name);
        for l in &plan.lists {
            if let Some(ty) = own(&l.name) {
                let part = |c: char| !c.is_alphanumeric();
                let ids = ty.trim_end_matches('>').rsplit(part).next().and_then(|t| t.strip_suffix("Id"));
                let new =
                    ids.map_or_else(|| format!("own_{}", l.name), |t| format!("{}_ids", super::snake(t)));
                let new = if own(&new).is_some() { format!("own_{}", l.name) } else { new };
                plan.renamed.insert(l.name.clone(), new);
            }
        }
        let mut names = HashMap::new();
        for key in plan.functions.iter().filter(|(_, f)| plan.moves(f) && !plan.makes(f)).map(|(k, _)| k) {
            let has = |name: &str| plan.functions.contains_key(&(plan.class.clone(), name.to_string()));
            let shared = |name: &str| plan.functions.contains_key(&(key.0.clone(), name.to_string()));
            if has(&key.1) {
                // `tree.depth_at(node)`, where `tree.depth()` is that of all of it.
                let new = format!("{}_at", key.1);
                if has(&new) || shared(&new) {
                    return None;
                }
                names.insert(key.clone(), new);
            }
        }
        plan.names = names;
        Some(plan)
    }

    /// Whether the function makes a holder, with its first objects: that is its `new`.
    fn makes(&self, f: &Function) -> bool {
        let gives = match &f.sig.output {
            syn::ReturnType::Type(_, ty) => type_name(ty).is_some_and(|n| n == self.class),
            syn::ReturnType::Default => false,
        };
        gives && f.owner.is_none() && self.moves(f)
    }

    /// The object that `add_node(..)` puts into a list of the holder's, written out: the list, and
    /// the object.
    fn added(&self, e: &Expr, world: &str) -> Option<(String, String)> {
        let Expr::MethodCall(c) = e else { return None };
        if !is_name(&c.receiver, world) {
            return None;
        }
        let f = self.functions.get(&("World".to_string(), c.method.to_string()))?;
        let [syn::Stmt::Expr(Expr::MethodCall(push), Some(_)), syn::Stmt::Expr(..)] = &f.block.stmts[..]
        else {
            return None;
        };
        let (Expr::Field(list), Some(object)) = (&*push.receiver, push.args.first()) else { return None };
        let syn::Member::Named(list) = &list.member else { return None };
        if push.method != "push" || !self.is_list(&list.to_string()) {
            return None;
        }
        let mut given: HashMap<String, &str> = HashMap::new();
        let params = f.sig.inputs.iter().filter_map(|p| match p {
            syn::FnArg::Typed(t) => Some(&*t.pat),
            syn::FnArg::Receiver(_) => None,
        });
        for (p, a) in params.zip(&c.args) {
            let syn::Pat::Ident(name) = p else { return None };
            // It can stand wherever the object's fields are filled.
            if !matches!(a, Expr::Path(_) | Expr::Lit(_)) {
                return None;
            }
            given.insert(name.ident.to_string(), &self.text[at(a)]);
        }
        Some((list.to_string(), self.filled(object, &given)?))
    }

    /// An object with what its function is given in the places of the parameters.
    fn filled(&self, object: &Expr, given: &HashMap<String, &str>) -> Option<String> {
        let text = &self.text[at(object)];
        match object {
            Expr::Path(_) => Some(given.get(text).map_or(text, |a| *a).to_string()),
            // One of an enum, with what is in it.
            Expr::Call(c) if matches!(&*c.func, Expr::Path(_)) => {
                let args: Option<Vec<String>> = c.args.iter().map(|a| self.filled(a, given)).collect();
                Some(format!("{}({})", &self.text[at(&*c.func)], args?.join(", ")))
            }
            Expr::Struct(object) if object.rest.is_none() => {
                let mut fields = Vec::new();
                for field in &object.fields {
                    let syn::Member::Named(name) = &field.member else { return None };
                    let mut value = self.text[at(&field.expr)].to_string();
                    for (param, a) in given {
                        value = super::ops::replace_word(&value, param, a);
                    }
                    let same = *name == value;
                    fields.push(if same { value } else { format!("{name}: {value}") });
                }
                Some(format!("{} {{ {} }}", &self.text[at(&object.path)], fields.join(", ")))
            }
            _ => None,
        }
    }

    /// What a function that becomes one of the holder's is called, if the holder has one of that name
    /// for itself.
    fn name(&self, key: &Key) -> Option<&str> {
        self.names.get(key).map(String::as_str)
    }

    /// Whether the function becomes one of the holder's.
    fn moves(&self, f: &Function) -> bool {
        f.of == "World" && f.sig.receiver().is_some() && !f.needs
    }

    fn is_list(&self, name: &str) -> bool {
        self.lists.iter().any(|l| l.name == name)
    }

    /// Whether something of the type has ids of the holder's in it.
    fn has_ids(&self, ty: &str) -> bool {
        self.lists.iter().any(|l| has_name(ty, &l.id))
    }

    fn is_holder(&self, ty: Option<&str>) -> bool {
        ty.is_some_and(|ty| bare_type(ty) == self.class)
    }

    /// Which functions need more of what is shared than the holder's lists.
    fn work_out(&mut self) {
        let mut calls: HashMap<Key, Vec<Key>> = HashMap::new();
        let mut needing: Vec<Key> = Vec::new();
        for (key, f) in &self.functions {
            let shares = f.of == "World" && f.sig.receiver().is_some();
            if !shares && f.world.is_none() {
                continue;
            }
            let mut uses = Uses {
                plan: self,
                world: if shares { "self" } else { "world" },
                scope: self.types.parameters(self.text, &f.of, f.sig),
                calls: Vec::new(),
                more: false,
            };
            uses.visit_block(f.block);
            // The functions of a trait stay as they are.
            if uses.more || f.of_trait {
                needing.push(key.clone());
            }
            calls.insert(key.clone(), uses.calls);
        }
        let mut callers: HashMap<&Key, Vec<&Key>> = HashMap::new();
        for (key, called) in &calls {
            called.iter().for_each(|to| callers.entry(to).or_default().push(key));
        }
        while let Some(key) = needing.pop() {
            let Some(f) = self.functions.get_mut(&key) else { continue };
            if !std::mem::replace(&mut f.needs, true) {
                needing.extend(callers.get(&key).into_iter().flatten().map(|k| (*k).clone()));
            }
        }
    }

    /// The function that a call names, and what it is called on.
    fn called(&self, e: &Expr, world: &str, scope: &Scope) -> Option<Key> {
        let key = match e {
            Expr::MethodCall(c) if is_name(&c.receiver, world) => ("World".to_string(), c.method.to_string()),
            Expr::MethodCall(c) => {
                let of = self.types.of(&c.receiver, scope)?;
                (bare_type(&of).to_string(), c.method.to_string())
            }
            Expr::Call(c) => {
                let Expr::Path(p) = &*c.func else { return None };
                let names: Vec<String> = p.path.segments.iter().map(|s| s.ident.to_string()).collect();
                match &names[..] {
                    [name] => (String::new(), name.clone()),
                    [of, name] if of == "Self" => {
                        (scope.get("self").cloned().unwrap_or_default(), name.clone())
                    }
                    [of, name] => (of.clone(), name.clone()),
                    _ => return None,
                }
            }
            _ => return None,
        };
        self.functions.contains_key(&key).then_some(key)
    }
}

/// Whether the expression is all that is shared, or a borrow of it.
fn is_world(e: &Expr, world: &str) -> bool {
    match e {
        Expr::Reference(r) => is_world(&r.expr, world),
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => is_world(&u.expr, world),
        _ => is_name(e, world),
    }
}

/// What a function uses of what is shared.
struct Uses<'p, 'a> {
    plan: &'p Plan<'a>,
    world: &'static str,
    scope: Scope,
    calls: Vec<Key>,
    /// Something else than the lists and other functions.
    more: bool,
}

impl<'e> Visit<'e> for Uses<'_, '_> {
    fn visit_expr_field(&mut self, f: &'e syn::ExprField) {
        if is_name(&f.base, self.world) {
            self.more |= !matches!(&f.member, syn::Member::Named(n) if self.plan.is_list(&n.to_string()));
        } else {
            self.visit_expr(&f.base);
        }
    }

    fn visit_expr(&mut self, e: &'e Expr) {
        let (receiver, args) = match e {
            Expr::MethodCall(c) => (Some(&*c.receiver), &c.args),
            Expr::Call(c) => (None, &c.args),
            _ => {
                self.more |= is_name(e, self.world);
                visit::visit_expr(self, e);
                return;
            }
        };
        let on = receiver.is_some_and(|r| is_name(r, self.world));
        let given = args.last().is_some_and(|a| is_world(a, self.world));
        if on || given {
            match self.plan.called(e, self.world, &self.scope) {
                Some(key) => self.calls.push(key),
                None => self.more = true,
            }
        }
        if let Some(r) = receiver.filter(|_| !on) {
            self.visit_expr(r);
        }
        let own = args.len() - usize::from(given);
        args.iter().take(own).for_each(|a| self.visit_expr(a));
    }

    fn visit_local(&mut self, l: &'e syn::Local) {
        visit::visit_local(self, l);
        let ty = match &l.pat {
            syn::Pat::Type(t) => Some(self.plan.text[at(&*t.ty)].to_string()),
            _ => l.init.as_ref().and_then(|i| self.plan.types.of(&i.expr, &self.scope)),
        };
        self.plan.types.bind(&l.pat, ty.as_deref(), &mut self.scope);
    }

    fn visit_expr_let(&mut self, l: &'e syn::ExprLet) {
        visit::visit_expr_let(self, l);
        let ty = self.plan.types.of(&l.expr, &self.scope);
        self.plan.types.bind(&l.pat, ty.as_deref(), &mut self.scope);
    }

    fn visit_macro(&mut self, m: &'e syn::Macro) {
        match arguments(m) {
            Some(args) => args.into_iter().for_each(|a| self.visit_expr(a)),
            None => self.more |= has_name(&self.plan.text[at(&m.tokens)], self.world),
        }
    }
}
