//! A program with one object that all the others belong to, such as a ledger, has all that it shares
//! in that object: `ledger.run()`, with `self.accounts[account]` in it, for `world.run(ledger)`.

use super::edits::{At, Edits, at};
use super::ids::Pool;
use super::snake;
use super::syntax::{
    Brackets, all_fields, all_functions, arguments, bare, is_name, names_in, parsed, takes_world, times,
    type_name,
};
use crate::ir::{ExprKind, MethodKind, walk};
use crate::specialize::Closed;
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::punctuated::Punctuated;
use syn::{Expr, Token};

/// The class of the object that all the others of the program belong to: `main` makes the only one
/// there is, or one after the other.
pub fn class_of(p: &Closed) -> Option<String> {
    let mut made: HashMap<String, (usize, bool)> = HashMap::new();
    for (key, m) in &p.methods {
        let mut see = |e: &crate::ir::Expr| {
            if let (ExprKind::New { .. }, crate::ir::Type::Class(class, _)) = (&e.kind, &e.ty) {
                let known = made.entry(class.clone()).or_insert((0, true));
                *known = (known.0 + 1, known.1 && *key == p.entry);
            }
        };
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    let methods = |class: &str| {
        p.methods.iter().filter(|((c, _), m)| c == class && m.kind == MethodKind::Instance).count()
    };
    let kin = |a: &str, b: &str| a != b && p.extends(a, b);
    let alone = |class: &str| !p.created.iter().any(|c| kin(c, class) || kin(class, c));
    let mut all: Vec<(usize, String)> = made
        .into_iter()
        .filter(|(class, (times, main))| *times == 1 && *main && alone(class))
        .map(|(class, _)| (methods(&class), class))
        .filter(|(methods, _)| *methods > 0)
        .collect();
    all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    all.into_iter().next().map(|(_, class)| class)
}

/// The program with what it shares in its one object of `root`'s, if it is made for that.
pub fn flattened(text: &str, root: &Pool, pools: &[Pool]) -> Option<String> {
    let file = parsed(text)?;
    let whole = snake(&root.of);
    let noun = whole.rsplit('_').next().unwrap_or(&whole).to_string();
    let ways = [(noun.clone(), true), (noun, false), ("world".to_string(), false)];
    ways.into_iter().find_map(|(noun, anew)| {
        let mut walk = Walk::new(text, &file, root, noun, anew)?;
        walk.lists = pools.iter().map(|p| p.name.clone()).collect();
        walk.ids = pools.iter().map(|p| p.id.clone()).collect();
        walk.file(&file);
        (!walk.lost && walk.created == 1 + usize::from(walk.maker.is_some())).then(|| walk.written(&file))
    })
}

/// What a name stands for.
#[derive(Clone, Copy, PartialEq)]
enum Is {
    /// The object's id: there is no more need of it.
    Id,
    /// The object, borrowed, where it is all that is shared.
    Shared,
    /// The object, borrowed, in a function that knows nothing else that is shared.
    Lent,
}

/// What a function does without, of what it was given.
#[derive(Clone, Copy, PartialEq)]
enum Goes {
    Id,
    Object,
    No,
}

/// The function that the walk is in.
#[derive(Default)]
struct Here {
    /// `self` is all that is shared.
    shared: bool,
    /// `self` is the object.
    object: bool,
    /// It makes the object.
    maker: bool,
    main: bool,
    /// What all that is shared is called now, and whether that is the object itself and not a borrow.
    name: String,
    itself: bool,
    /// There is no object yet.
    before: bool,
    /// In a loop, or a closure.
    again: usize,
}

struct Walk<'a> {
    edits: Edits<'a>,
    root: &'a Pool,
    /// What the object is called where it is given for all that is shared.
    noun: String,
    /// Where it is made, it is called that, too.
    anew: bool,
    /// The fields of what is shared, but for the list of the object, with their types.
    fields: Vec<(String, String)>,
    /// What they have at first.
    values: HashMap<String, String>,
    /// The fields that the object has itself, with their types.
    own: Vec<(String, String)>,
    /// The fields of its literal that ask for something that is shared.
    later: Vec<At>,
    /// The types of the positions in lists of objects.
    ids: HashSet<String>,
    /// The fields of the object that have other names now.
    renamed: HashMap<String, String>,
    /// The fields of others that are the object's id.
    gone: HashSet<String>,
    /// What the functions of each name do without.
    functions: HashMap<String, Vec<Vec<Goes>>>,
    /// The functions that are given what is shared, but know nothing of the object.
    strangers: HashSet<String>,
    /// The lists of objects among what is shared.
    lists: HashSet<String>,
    /// The parameters of the maker that are always the same constant.
    constants: HashMap<usize, String>,
    /// The method that makes the object.
    maker: Option<String>,
    names: HashMap<String, Is>,
    /// What stands in the place of a name, which is there once.
    given: HashMap<String, String>,
    here: Here,
    created: usize,
    lost: bool,
}

fn is_id_type(ty: &syn::Type, root: &Pool) -> bool {
    type_name(ty).is_some_and(|n| n == root.id)
}

/// The fields of `let world = &mut World { .. };`.
fn first_values(s: &syn::Stmt) -> Option<impl Iterator<Item = &syn::FieldValue>> {
    let syn::Stmt::Local(syn::Local { init: Some(init), .. }) = s else { return None };
    let value = match &*init.expr {
        Expr::Reference(r) => &r.expr,
        e => e,
    };
    match value {
        Expr::Struct(w) if w.path.is_ident("World") => Some(w.fields.iter()),
        _ => None,
    }
}

fn is_lent_object(ty: &syn::Type, root: &Pool) -> bool {
    matches!(ty, syn::Type::Reference(r) if type_name(&r.elem).is_some_and(|n| n == root.of))
}

impl<'a> Walk<'a> {
    fn new(text: &'a str, file: &'a syn::File, root: &'a Pool, noun: String, anew: bool) -> Option<Walk<'a>> {
        let named = |of: &str| {
            let (_, fields) = all_fields(file).find(|(n, _)| n == of)?;
            let named = |f: &syn::Field| Some((f.ident.as_ref()?.to_string(), text[at(&f.ty)].to_string()));
            fields.iter().map(named).collect::<Option<Vec<_>>>()
        };
        let mut fields = named("World")?;
        fields.retain(|(n, _)| *n != root.name);
        let own = named(&root.of)?;
        let taken = |n: &String| own.iter().chain(&fields).any(|(f, _)| f == n);
        let mut renamed = HashMap::new();
        for (name, ty) in &own {
            if fields.iter().any(|(f, _)| f == name) {
                // A list of ids beside the objects.
                let part = |c: char| !c.is_alphanumeric();
                let ids = ty.trim_end_matches('>').rsplit(part).next().and_then(|t| t.strip_suffix("Id"));
                let new = ids.map_or_else(|| format!("own_{name}"), |t| format!("{}_ids", snake(t)));
                let new = if taken(&new) { format!("own_{name}") } else { new };
                renamed.insert(name.clone(), new);
            }
        }
        let mut gone = HashSet::new();
        for (_, fields) in all_fields(file) {
            let ids = fields.iter().filter(|f| is_id_type(&f.ty, root));
            gone.extend(ids.filter_map(|f| Some(f.ident.as_ref()?.to_string())));
        }
        // A field that is something else elsewhere cannot be told from it.
        for (_, fields) in all_fields(file) {
            for f in fields {
                if !is_id_type(&f.ty, root) && f.ident.as_ref().is_some_and(|n| gone.contains(&n.to_string()))
                {
                    return None;
                }
            }
        }
        let mut functions: HashMap<String, Vec<Vec<Goes>>> = HashMap::new();
        let mut maker = None;
        let knows = |of: &str| {
            let fields = all_fields(file).filter(|(n, _)| n.split("::").next() == Some(of));
            fields.flat_map(|(_, fields)| fields).any(|f| is_id_type(&f.ty, root))
        };
        let mut strangers = HashSet::new();
        for (of, _, sig, block) in all_functions(file) {
            let goes = goes(&of, sig, root);
            if takes_world(sig.inputs.last()).is_some()
                && of != root.of
                && goes.iter().all(|g| *g == Goes::No)
                && !knows(&of)
            {
                strangers.insert(sig.ident.to_string());
            }
            functions.entry(sig.ident.to_string()).or_default().push(goes);
            let makes = matches!(&sig.output, syn::ReturnType::Type(_, t) if is_id_type(t, root));
            if of == "World" && makes && text[at(block)].contains(&format!("self.{}.push(", root.name)) {
                maker = Some(sig.ident.to_string());
            }
        }
        let made = text.matches(&format!(".{}.push(", root.name)).count();
        let new = functions.contains_key("new")
            && all_functions(file).any(|(of, _, sig, _)| of == root.of && sig.ident == "new");
        if made != 1 || new {
            return None;
        }
        let main = all_functions(file).find(|(_, _, sig, _)| sig.ident == "main");
        let values = main.and_then(|(_, _, _, block)| block.stmts.iter().find_map(first_values));
        let values = values.into_iter().flatten().filter_map(|f| match &f.member {
            syn::Member::Named(n) => Some((n.to_string(), text[at(&f.expr)].to_string())),
            syn::Member::Unnamed(_) => None,
        });
        let constants = maker.as_ref().map_or_else(HashMap::new, |m| constants(text, file, m));
        Some(Walk {
            edits: Edits::new(text),
            root,
            noun,
            anew,
            fields,
            values: values.collect(),
            own,
            later: Vec::new(),
            ids: HashSet::new(),
            renamed,
            gone,
            functions,
            strangers,
            lists: HashSet::new(),
            constants,
            maker,
            names: HashMap::new(),
            given: HashMap::new(),
            here: Here::default(),
            created: 0,
            lost: false,
        })
    }

    fn file(&mut self, file: &'a syn::File) {
        for (_, fields) in all_fields(file) {
            if let syn::Fields::Named(f) = fields {
                let left = f.named.iter().filter(|f| !is_id_type(&f.ty, self.root));
                self.fewer(f.brace_token.span, left.map(at).collect(), f.named.len());
            }
        }
        for item in &file.items {
            match item {
                syn::Item::Struct(s) if s.ident == "World" || s.ident == self.root.id => {}
                syn::Item::Struct(s) if s.ident == self.root.of => {
                    for f in &s.fields {
                        self.visit_type(&f.ty);
                        if let Some(name) = &f.ident
                            && let Some(new) = self.renamed.get(&name.to_string())
                        {
                            self.edits.put(at(name), new);
                        }
                    }
                    let more = self.fields.iter().map(|(n, ty)| format!("{n}: {ty},\n"));
                    let more: String = more.collect();
                    match &s.fields {
                        syn::Fields::Named(f) => {
                            let end = f.brace_token.span.inside().end;
                            let comma = if f.named.empty_or_trailing() { "" } else { ",\n" };
                            self.edits.put(end..end, format!("{comma}{more}"));
                        }
                        _ => {
                            let end = s.semi_token.as_ref().map_or(at(s).end..at(s).end, at);
                            self.edits.put(end, format!(" {{\n{more}}}"));
                        }
                    }
                }
                syn::Item::Struct(s) => self.types(&s.fields),
                syn::Item::Enum(e) => e.variants.iter().for_each(|v| self.types(&v.fields)),
                syn::Item::Impl(i) => {
                    if type_name(&i.self_ty).is_some_and(|n| n == "World") {
                        self.edits.put(at(&i.self_ty), &self.root.of);
                    }
                    i.items.iter().filter(|f| !matches!(f, syn::ImplItem::Fn(_))).for_each(|f| {
                        self.visit_impl_item(f);
                    });
                }
                _ => {}
            }
        }
        for (of, of_trait, sig, block) in all_functions(file) {
            self.function(&of, of_trait, sig, block);
        }
    }

    fn types(&mut self, fields: &'a syn::Fields) {
        for f in fields {
            if !is_id_type(&f.ty, self.root) {
                self.visit_type(&f.ty);
            }
        }
    }

    /// Leaves only some of the things in brackets there.
    fn fewer(&mut self, bracket: impl Brackets, left: Vec<At>, many: usize) {
        if left.len() < many {
            let left: Vec<String> = left.iter().map(|p| self.edits.rendered(p)).collect();
            self.edits.instead(bracket.inside(), left.join(", "));
        }
    }

    fn function(&mut self, of: &str, of_trait: bool, sig: &'a syn::Signature, block: &'a syn::Block) {
        let root = self.root;
        let name = sig.ident.to_string();
        let given = takes_world(sig.inputs.last()).is_some();
        let has_self = matches!(sig.inputs.first(), Some(syn::FnArg::Receiver(_)));
        let shared = of == "World" && has_self;
        let maker = shared && self.maker.as_ref().is_some_and(|m| *m == name);
        let main = of.is_empty() && name == "main";
        self.names.clear();
        self.given.clear();
        self.here = Here {
            shared,
            object: of == root.of && has_self,
            maker,
            main,
            name: if shared { "self".to_string() } else { self.noun.clone() },
            itself: false,
            before: main || maker,
            again: 0,
        };
        let goes = goes(of, sig, root);
        self.lost |= of_trait && goes.iter().any(|g| *g != Goes::No);
        let mut left: Vec<At> = Vec::new();
        for (i, p) in sig.inputs.iter().filter(|p| matches!(p, syn::FnArg::Typed(_))).enumerate() {
            let syn::FnArg::Typed(t) = p else { continue };
            let name = match &*t.pat {
                syn::Pat::Ident(i) => i.ident.to_string(),
                _ => String::new(),
            };
            match goes[i] {
                Goes::Id => _ = self.names.insert(name, Is::Id),
                Goes::Object => _ = self.names.insert(name, Is::Shared),
                Goes::No if maker && self.constants.contains_key(&i) => {
                    self.given.insert(name, self.constants[&i].clone());
                }
                Goes::No => {
                    left.push(at(p));
                    if is_lent_object(&t.ty, root) {
                        self.names.insert(name, Is::Lent);
                    } else if name == self.noun && !(given && i + 1 == goes.len()) {
                        self.lost = true;
                    }
                    if given && i + 1 == goes.len() {
                        self.edits.put(at(&*t.pat), &self.noun);
                    }
                    self.visit_type(&t.ty);
                }
            }
        }
        if let syn::ReturnType::Type(_, ty) = &sig.output {
            if maker { self.edits.put(at(ty), "Self") } else { self.visit_type(ty) }
        }
        if maker {
            self.edits.put(at(&sig.ident), "new");
        } else if has_self {
            left.insert(0, at(&sig.inputs[0]));
        }
        self.fewer(sig.paren_token.span, left, sig.inputs.len());
        self.visit_block(block);
    }

    fn written(&self, file: &syn::File) -> String {
        let is = |item: &syn::Item, name: &str| matches!(item, syn::Item::Struct(s) if s.ident == name);
        let mut out = String::new();
        for item in &file.items {
            if is(item, "World") || is(item, &self.root.id) {
                continue;
            }
            out.push_str(&self.edits.rendered(&at(item)));
            out.push_str(if matches!(item, syn::Item::Use(_)) { "\n" } else { "\n\n" });
        }
        out
    }

    /// All that is shared, where a borrow of it is asked for.
    fn borrowed(&self, changes: bool) -> String {
        match (self.here.itself, changes) {
            (false, _) => self.here.name.clone(),
            (true, true) => format!("&mut {}", self.here.name),
            (true, false) => format!("&{}", self.here.name),
        }
    }

    fn is_shared(&self, e: &Expr) -> bool {
        is_name(e, if self.here.shared { "self" } else { "world" })
    }

    /// The list that has the object.
    fn is_list(&self, e: &Expr) -> bool {
        matches!(bare(e), Expr::Field(f) if self.is_shared(&f.base)
            && matches!(&f.member, syn::Member::Named(n) if *n == self.root.name))
    }

    fn named(&self, e: &Expr, is: Is) -> bool {
        let Expr::Path(p) = e else { return false };
        p.path.get_ident().is_some_and(|n| self.names.get(&n.to_string()) == Some(&is))
    }

    fn is_id(&self, e: &Expr) -> bool {
        match e {
            Expr::Path(_) => self.named(e, Is::Id),
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => self.is_id(&u.expr),
            Expr::Paren(p) => self.is_id(&p.expr),
            Expr::Field(f) => {
                matches!(&f.member, syn::Member::Named(n) if self.gone.contains(&n.to_string()))
            }
            _ => false,
        }
    }

    /// Whether the expression is the object where it lies.
    fn is_object(&self, e: &Expr) -> bool {
        match bare(e) {
            Expr::Index(i) if self.is_list(&i.expr) => match &*i.index {
                Expr::Field(f) if matches!(f.member, syn::Member::Unnamed(_)) => self.is_id(&f.base),
                id => self.is_id(id),
            },
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => self.named(&u.expr, Is::Shared),
            e => self.named(e, Is::Shared),
        }
    }

    /// What is worked out before there is an object has none.
    fn use_shared(&mut self) {
        self.lost |= self.here.before;
    }

    /// The arguments of a call, but for those that the function does without.
    fn arguments(&mut self, name: &str, args: &'a Punctuated<Expr, Token![,]>, paren: &syn::token::Paren) {
        // What has nothing to do with the object has what it shares elsewhere.
        self.lost |=
            self.here.main && self.strangers.contains(name) && args.last().is_some_and(|a| self.is_shared(a));
        let mut left = Vec::new();
        for (i, a) in args.iter().enumerate() {
            let object = match a {
                Expr::Reference(r) => self.is_object(&r.expr),
                _ => self.named(a, Is::Shared),
            };
            let goes = if self.is_id(a) {
                Goes::Id
            } else if object {
                let own = self.functions.get(name).into_iter().flatten().filter(|p| p.len() == args.len());
                let all: Vec<Goes> = own.map(|p| p[i]).collect();
                self.lost |= all.iter().any(|g| *g != all[0]);
                all.first().copied().unwrap_or(Goes::No)
            } else {
                Goes::No
            };
            if goes == Goes::No {
                self.visit_expr(a);
                left.push(at(a));
            } else if goes == Goes::Object {
                self.use_shared();
            }
        }
        self.fewer(paren.span, left, args.len());
    }

    /// What takes the place of the statements that make the object: `let mut ledger = Ledger { .. };`.
    fn makes(&mut self, stmts: &'a [syn::Stmt], i: usize) -> Option<usize> {
        let push = |s: &'a syn::Stmt| match s {
            syn::Stmt::Expr(Expr::MethodCall(c), _)
                if self.is_list(&c.receiver) && c.method == "push" && c.args.len() == 1 =>
            {
                Some(&c.args[0])
            }
            _ => None,
        };
        // `let ledger = Ledger { .. };` can come before `world.ledgers.push(ledger);`.
        let named = match &stmts[i] {
            syn::Stmt::Local(l) => match (&l.pat, &l.init) {
                (syn::Pat::Ident(n), Some(init)) => Some((n.ident.to_string(), &*init.expr)),
                _ => None,
            },
            _ => None,
        };
        let (made, last) = match &named {
            Some((name, made)) => {
                let next = push(stmts.get(i + 1)?)?;
                (is_name(next, name) && matches!(made, Expr::Struct(_))).then_some((*made, i + 1))?
            }
            None => (push(&stmts[i])?, i),
        };
        let next = stmts.get(last + 1)?;
        let (id, end) = match next {
            syn::Stmt::Local(l) => {
                let syn::Pat::Ident(id) = &l.pat else { return None };
                (Some(id.ident.to_string()), at(l).end)
            }
            e @ syn::Stmt::Expr(_, None) => (None, at(e).end),
            _ => return None,
        };
        let anew = self.here.maker && self.anew;
        let own = named.map_or_else(|| self.noun.clone(), |(name, _)| name);
        let name = if anew { self.noun.clone() } else { id.clone().unwrap_or(own) };
        // What asks for something that is shared gets its value once the object is there.
        let mut later: Vec<(&'a syn::FieldValue, String)> = Vec::new();
        if let Expr::Struct(s) = made {
            let shared = if self.here.shared { "self" } else { "world" };
            for f in &s.fields {
                let mut words = HashSet::new();
                names_in(f.expr.to_token_stream(), &mut words);
                if words.contains(shared) {
                    let syn::Member::Named(field) = &f.member else { return None };
                    later.push((f, self.first(&field.to_string())?));
                }
            }
        }
        self.later = later.iter().map(|(f, _)| at(*f)).collect();
        self.visit_expr(made);
        self.created += 1;
        self.here.before = false;
        (self.here.name, self.here.itself) = (name.clone(), true);
        let mut after = String::new();
        for (f, first) in &later {
            self.visit_expr(&f.expr);
            let syn::Member::Named(field) = &f.member else { return None };
            let field = field.to_string();
            let field = self.renamed.get(&field).unwrap_or(&field);
            after.push_str(&format!("\n{name}.{field} = {};", self.edits.rendered(&at(&f.expr))));
            self.edits.instead(at(*f), format!("{field}: {first}"));
        }
        let mut object = self.edits.rendered(&at(made));
        let more: String = self
            .fields
            .iter()
            .map(|(n, _)| format!(", {n}: {}", self.values.get(n).map_or("Vec::new()", String::as_str)))
            .collect();
        match object.trim_end().strip_suffix('}') {
            Some(inside) => {
                let inside = inside.trim_end().trim_end_matches(',').len();
                object.replace_range(inside.., &format!("{more} }}"));
            }
            None if is_name(made, &self.root.of) => {
                object.push_str(&format!(" {{ {} }}", more.trim_start_matches(", ")));
            }
            None => return None,
        }
        let start = at(&stmts[i]).start;
        let new = match id {
            Some(id) => {
                self.names.insert(id, Is::Id);
                format!("let mut {name} = {object};{after}")
            }
            None if after.is_empty() => object,
            None => format!("let mut {name} = {object};{after}\n{name}"),
        };
        self.edits.instead(start..end, new);
        Some(last + 2)
    }

    /// A value for the field of the object until it has its own: a position is 0.
    fn first(&self, field: &str) -> Option<String> {
        let ty = self.own.iter().find(|(n, _)| n == field).map(|(_, ty)| ty)?;
        self.ids.contains(ty).then(|| format!("{ty}(0)"))
    }

    /// Whether the statement is `world.units.truncate(0);`, and of which list.
    fn clears(&self, s: &syn::Stmt) -> Option<String> {
        let syn::Stmt::Expr(Expr::MethodCall(c), Some(_)) = s else { return None };
        let Expr::Field(f) = &*c.receiver else { return None };
        let syn::Member::Named(name) = &f.member else { return None };
        let all = c.method == "clear" || c.method == "truncate" && c.args.first().is_some_and(is_zero);
        (all && self.is_shared(&f.base)).then(|| name.to_string())
    }

    fn statement(&mut self, stmts: &'a [syn::Stmt], i: usize) -> usize {
        let s = &stmts[i];
        if (self.here.maker || self.here.main)
            && self.here.before
            && let Some(next) = self.makes(stmts, i)
        {
            return next;
        }
        if let syn::Stmt::Local(l) = s
            && let Some(init) = &l.init
            && let syn::Pat::Ident(name) = &l.pat
        {
            let name = name.ident.to_string();
            if self.here.main && first_values(s).is_some() {
                self.edits.without(at(s));
                return i + 1;
            }
            let value = match &*init.expr {
                Expr::Reference(r) => &r.expr,
                e => e,
            };
            if self.here.main
                && let Expr::MethodCall(c) = value
                && self.is_shared(&c.receiver)
                && self.maker.as_ref().is_some_and(|m| c.method == m)
            {
                // Each time around, there is a new one: nothing of the last one may be left.
                let left: HashSet<String> = stmts[i..].iter().filter_map(|s| self.clears(s)).collect();
                let all = self.fields.iter().all(|(n, _)| left.contains(n));
                self.lost |= self.here.again > 0 && !all;
                self.arguments("", &c.args, &c.paren_token);
                if !self.constants.is_empty() {
                    let left = c.args.iter().enumerate().filter(|(i, _)| !self.constants.contains_key(i));
                    self.fewer(c.paren_token.span, left.map(|(_, a)| at(a)).collect(), c.args.len());
                }
                let args = self.edits.rendered(&(at(&c.method).end..at(c).end));
                self.edits.instead(at(s), format!("let mut {name} = {}::new{args};", self.root.of));
                self.created += 1;
                self.here.before = false;
                (self.here.name, self.here.itself) = (name.clone(), true);
                self.names.insert(name, Is::Id);
                return i + 1;
            }
            if self.is_id(value) || matches!(&*init.expr, Expr::Reference(_)) && self.is_object(value) {
                let is = if self.is_id(value) { Is::Id } else { Is::Shared };
                self.edits.without(at(s));
                self.names.insert(name, is);
                return i + 1;
            }
        }
        if self.here.main && self.created > 0 && self.clears(s).is_some() {
            self.edits.without(at(s));
            return i + 1;
        }
        self.visit_stmt(s);
        i + 1
    }

    /// What is in the part of the program, with the names that it gives forgotten after it.
    fn within(&mut self, inside: impl FnOnce(&mut Self)) {
        let names = self.names.clone();
        inside(self);
        self.names = names;
    }

    fn again(&mut self, inside: impl FnOnce(&mut Self)) {
        self.here.again += 1;
        self.within(inside);
        self.here.again -= 1;
    }
}

/// What the parameters of the maker are that are always the same, by their places, where that can stand
/// in the places of their names.
fn constants(text: &str, file: &syn::File, maker: &str) -> HashMap<usize, String> {
    let mut given = Constants { text, maker, found: HashMap::new() };
    given.visit_file(file);
    let mut constants = given.found;
    let made = all_functions(file).find(|(of, _, sig, _)| of == "World" && sig.ident == maker);
    let Some((_, _, sig, block)) = made else { return HashMap::new() };
    let params = sig.inputs.iter().filter(|p| matches!(p, syn::FnArg::Typed(_)));
    for (i, p) in params.enumerate() {
        let syn::FnArg::Typed(t) = p else { continue };
        let once = |name: &syn::Ident| times(block.to_token_stream(), name) <= 1;
        let fine = matches!(&*t.pat, syn::Pat::Ident(n) if n.mutability.is_none() && once(&n.ident));
        if !fine {
            constants.remove(&i);
        }
    }
    constants
}

/// The arguments of the call that makes the object that are the same whatever happens before.
struct Constants<'a> {
    text: &'a str,
    maker: &'a str,
    found: HashMap<usize, String>,
}

impl<'a> Visit<'a> for Constants<'_> {
    fn visit_expr_method_call(&mut self, c: &'a syn::ExprMethodCall) {
        if c.method == self.maker {
            let constant = c.args.iter().enumerate().filter(|(_, a)| is_constant(a));
            self.found = constant.map(|(i, a)| (i, self.text[at(a)].to_string())).collect();
        }
        visit::visit_expr_method_call(self, c);
    }
}

fn is_constant(e: &Expr) -> bool {
    match e {
        Expr::Lit(_) => true,
        Expr::Path(p) => {
            let whole = p.path.segments.len() > 1;
            whole || p.path.get_ident().is_some_and(|n| n.to_string().starts_with(char::is_uppercase))
        }
        Expr::Call(c) => is_constant(&c.func) && c.args.iter().all(is_constant),
        Expr::Unary(u) => is_constant(&u.expr),
        Expr::Repeat(r) => is_constant(&r.expr) && is_constant(&r.len),
        Expr::Array(a) => a.elems.iter().all(is_constant),
        Expr::Tuple(t) => t.elems.iter().all(is_constant),
        Expr::Macro(m) if m.mac.path.is_ident("vec") => {
            m.mac.tokens.is_empty() || arguments(&m.mac).is_some_and(|args| args.into_iter().all(is_constant))
        }
        _ => false,
    }
}

/// Which of its parameters, but for `self`, a function does without.
fn goes(of: &str, sig: &syn::Signature, root: &Pool) -> Vec<Goes> {
    let has_self = matches!(sig.inputs.first(), Some(syn::FnArg::Receiver(_)));
    let shares = of == "World" && has_self || takes_world(sig.inputs.last()).is_some();
    let typed = sig.inputs.iter().filter_map(|p| match p {
        syn::FnArg::Typed(t) => Some(&*t.ty),
        syn::FnArg::Receiver(_) => None,
    });
    typed
        .map(|ty| match ty {
            _ if is_id_type(ty, root) => Goes::Id,
            _ if shares && is_lent_object(ty, root) => Goes::Object,
            _ => Goes::No,
        })
        .collect()
}

fn is_zero(e: &Expr) -> bool {
    matches!(e, Expr::Lit(l) if matches!(&l.lit, syn::Lit::Int(i) if i.base10_digits() == "0"))
}

impl<'a> Visit<'a> for Walk<'a> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        self.within(|w| {
            let mut i = 0;
            while i < b.stmts.len() {
                i = w.statement(&b.stmts, i);
            }
        });
    }

    fn visit_expr(&mut self, e: &'a Expr) {
        if self.is_id(e) {
            // The one that makes the object gives it.
            self.lost |= !(self.here.maker && self.here.itself && is_name(e, &self.here.name));
            return;
        }
        match e {
            Expr::Reference(r) if self.is_object(&r.expr) => {
                self.use_shared();
                self.edits.put(at(e), self.borrowed(r.mutability.is_some()));
            }
            _ if self.named(e, Is::Shared) => {
                self.use_shared();
                self.edits.put(at(e), self.borrowed(true));
            }
            _ if self.is_object(e) => {
                self.use_shared();
                self.edits.put(at(e), self.here.name.clone());
            }
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_expr_field(&mut self, f: &'a syn::ExprField) {
        let object = self.is_object(&f.base);
        let lent = self.here.object && is_name(&f.base, "self") || self.named(&f.base, Is::Lent);
        if (object || lent)
            && let syn::Member::Named(name) = &f.member
            && let Some(new) = self.renamed.get(&name.to_string())
        {
            self.edits.put(at(name), new);
        }
        if object || self.is_shared(&f.base) {
            self.use_shared();
            // The list has only the object, which is found in no other way.
            self.lost |= matches!(&f.member, syn::Member::Named(n) if !object
                && (*n == self.root.name || self.here.main && !self.lists.contains(&n.to_string())));
            self.edits.put(at(&f.base), self.here.name.clone());
        } else {
            self.visit_expr(&f.base);
        }
    }

    fn visit_expr_method_call(&mut self, c: &'a syn::ExprMethodCall) {
        if self.is_object(&c.receiver) || self.is_shared(&c.receiver) {
            self.use_shared();
            self.lost |= self.maker.as_ref().is_some_and(|m| c.method == m);
            self.edits.put(at(&c.receiver), self.here.name.clone());
        } else {
            self.visit_expr(&c.receiver);
        }
        if let Some(t) = &c.turbofish {
            self.visit_angle_bracketed_generic_arguments(t);
        }
        self.arguments(&c.method.to_string(), &c.args, &c.paren_token);
    }

    fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
        self.visit_expr(&c.func);
        let name = match &*c.func {
            Expr::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
            _ => None,
        };
        self.arguments(&name.unwrap_or_default(), &c.args, &c.paren_token);
    }

    fn visit_expr_path(&mut self, p: &'a syn::ExprPath) {
        let e = p.path.get_ident().map(ToString::to_string);
        if e.as_deref() == Some(if self.here.shared { "self" } else { "world" }) {
            self.use_shared();
            self.edits.put(at(p), self.borrowed(true));
            return;
        }
        if let Some(value) = e.and_then(|n| self.given.get(&n)) {
            self.edits.put(at(p), value);
            return;
        }
        visit::visit_expr_path(self, p);
    }

    fn visit_expr_reference(&mut self, r: &'a syn::ExprReference) {
        if self.is_shared(&r.expr) {
            self.use_shared();
            self.edits.put(at(r), self.borrowed(r.mutability.is_some()));
            return;
        }
        visit::visit_expr_reference(self, r);
    }

    fn visit_expr_struct(&mut self, s: &'a syn::ExprStruct) {
        self.visit_path(&s.path);
        let object = s.path.is_ident(&self.root.of) || self.here.object && s.path.is_ident("Self");
        let mut left = Vec::new();
        for f in &s.fields {
            let syn::Member::Named(name) = &f.member else {
                self.visit_expr(&f.expr);
                left.push(at(f));
                continue;
            };
            let name = name.to_string();
            if self.gone.contains(&name) && self.is_id(&f.expr) {
                continue;
            }
            if self.later.contains(&at(f)) {
                left.push(at(f));
                continue;
            }
            self.visit_expr(&f.expr);
            let new = self.renamed.get(&name).filter(|_| object);
            if new.is_some() || f.colon_token.is_none() && self.given.contains_key(&name) {
                let value = self.edits.rendered(&at(&f.expr));
                self.edits.instead(at(f), format!("{}: {value}", new.unwrap_or(&name)));
            }
            left.push(at(f));
        }
        self.lost |= s.rest.is_some() && left.len() < s.fields.len();
        self.fewer(s.brace_token.span, left, s.fields.len());
        if let Some(rest) = &s.rest {
            self.visit_expr(rest);
        }
    }

    fn visit_pat_struct(&mut self, s: &'a syn::PatStruct) {
        self.visit_path(&s.path);
        self.lost |= s.path.is_ident(&self.root.of) && !self.renamed.is_empty();
        let mut left = Vec::new();
        for f in &s.fields {
            if matches!(&f.member, syn::Member::Named(n) if self.gone.contains(&n.to_string())) {
                match &*f.pat {
                    syn::Pat::Ident(i) => _ = self.names.insert(i.ident.to_string(), Is::Id),
                    syn::Pat::Wild(_) => {}
                    _ => self.lost = true,
                }
                continue;
            }
            self.visit_pat(&f.pat);
            left.push(at(f));
        }
        let many = s.fields.len();
        if left.is_empty() && many > 0 {
            self.edits.instead(s.brace_token.span.inside(), "..");
        } else if s.rest.is_some() {
            left.extend(s.rest.as_ref().map(at));
            self.fewer(s.brace_token.span, left, many + 1);
        } else {
            self.fewer(s.brace_token.span, left, many);
        }
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        let name = p.ident.to_string();
        // Another thing of the name would hide what is shared.
        self.lost |= name == self.here.name;
        self.names.remove(&name);
        visit::visit_pat_ident(self, p);
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        if let Some(init) = &l.init {
            self.visit_expr(&init.expr);
            if let Some((_, other)) = &init.diverge {
                self.visit_expr(other);
            }
        }
        self.visit_pat(&l.pat);
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        self.within(|w| visit::visit_arm(w, a));
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        self.within(|w| {
            w.visit_expr(&i.cond);
            w.visit_block(&i.then_branch);
        });
        if let Some((_, other)) = &i.else_branch {
            self.visit_expr(other);
        }
    }

    fn visit_expr_for_loop(&mut self, l: &'a syn::ExprForLoop) {
        self.visit_expr(&l.expr);
        self.again(|w| {
            w.visit_pat(&l.pat);
            w.visit_block(&l.body);
        });
    }

    fn visit_expr_while(&mut self, l: &'a syn::ExprWhile) {
        self.again(|w| visit::visit_expr_while(w, l));
    }

    fn visit_expr_loop(&mut self, l: &'a syn::ExprLoop) {
        self.again(|w| visit::visit_expr_loop(w, l));
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        // One that is given what is shared has a name of its own for it.
        let given = c.inputs.iter().any(|p| match p {
            syn::Pat::Ident(i) => i.ident == "world",
            syn::Pat::Type(t) => matches!(&*t.pat, syn::Pat::Ident(i) if i.ident == "world"),
            _ => false,
        });
        self.lost |= given;
        self.again(|w| visit::visit_expr_closure(w, c));
    }

    fn visit_path(&mut self, p: &'a syn::Path) {
        for s in &p.segments {
            self.lost |= s.ident == self.root.id;
            if s.ident == "World" {
                self.edits.put(at(&s.ident), &self.root.of);
            }
        }
        visit::visit_path(self, p);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        let mut words = HashSet::new();
        match arguments(m) {
            Some(args) => {
                for a in args {
                    self.visit_expr(a);
                    if let Expr::Lit(l) = a {
                        names_in(l.to_token_stream(), &mut words);
                    }
                }
            }
            None => names_in(m.tokens.clone(), &mut words),
        }
        self.lost |= words.iter().any(|w| w == "world" || self.names.contains_key(w));
    }
}
