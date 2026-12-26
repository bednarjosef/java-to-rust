//! The types of places in the written program, as far as its declarations tell them. References and
//! boxes count as what they lead to.

use super::edits::at;
use super::syntax::{all_functions, arguments, type_name};
use crate::visit::{self, Visit};
use hashbrown::HashMap;
use syn::{BinOp, Expr, Pat, Type};

pub struct Types {
    fields: HashMap<String, HashMap<String, Type>>,
    /// What the functions give, by the type whose `impl` they are in and their name.
    returns: HashMap<(String, String), Type>,
    /// The constants and statics.
    constants: HashMap<String, Type>,
}

/// Where a local gets its value from.
enum Source<'a> {
    Typed(&'a Type),
    Value(&'a Expr),
    /// It is one element of it.
    Element(&'a Expr),
    /// It is what is in it, if something is.
    Inside(&'a Expr),
    /// It is a field of such a struct.
    Field(String, String),
    Unknown,
}

struct Local<'a> {
    name: String,
    /// Where the name stands for it.
    from: usize,
    to: usize,
    source: Source<'a>,
}

/// The locals of a function, in the order in which they are declared.
pub struct Locals<'a> {
    of: String,
    all: Vec<Local<'a>>,
    /// What is put into the locals that hold a list, each with its place.
    put: Vec<(String, &'a Expr)>,
}

impl Types {
    pub fn new(file: &syn::File) -> Types {
        let mut fields = HashMap::new();
        for item in &file.items {
            if let syn::Item::Struct(s) = item {
                let named =
                    s.fields.iter().filter_map(|f| Some((f.ident.as_ref()?.to_string(), f.ty.clone())));
                fields.insert(s.ident.to_string(), named.collect());
            }
        }
        let mut returns = HashMap::new();
        for (of, _, sig, _) in all_functions(file) {
            if let syn::ReturnType::Type(_, ty) = &sig.output {
                returns.insert((of, sig.ident.to_string()), (**ty).clone());
            }
        }
        let constants = file.items.iter().filter_map(|item| match item {
            syn::Item::Const(c) => Some((c.ident.to_string(), (*c.ty).clone())),
            syn::Item::Static(s) => Some((s.ident.to_string(), (*s.ty).clone())),
            _ => None,
        });
        Types { fields, returns, constants: constants.collect() }
    }

    pub fn field(&self, of: &str, name: &str) -> Option<&Type> {
        self.fields.get(of)?.get(name)
    }

    /// What a method of a type gives.
    pub fn gives(&self, of: &str, method: &str) -> Option<Type> {
        Some(plain(own(self.returns.get(&(of.to_string(), method.to_string()))?, of)))
    }

    /// The structs that have such a field.
    pub fn with(&self, field: &str) -> Vec<String> {
        self.fields.iter().filter(|(_, f)| f.contains_key(field)).map(|(of, _)| of.clone()).collect()
    }

    /// The type of an expression in the function that has the locals.
    pub fn of(&self, e: &Expr, locals: &Locals) -> Option<Type> {
        self.look(e, locals, 12)
    }

    fn look(&self, e: &Expr, locals: &Locals, deep: usize) -> Option<Type> {
        let deep = deep.checked_sub(1)?;
        let found = match e {
            Expr::Paren(p) => self.look(&p.expr, locals, deep)?,
            Expr::Reference(r) => self.look(&r.expr, locals, deep)?,
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => self.look(&u.expr, locals, deep)?,
            Expr::Try(t) => part(&self.look(&t.expr, locals, deep)?, 0)?,
            Expr::Path(p) => {
                let name = p.path.get_ident()?.to_string();
                if name == "self" {
                    return named(&locals.of);
                }
                let here = at(e).start;
                let known = locals.all.iter().rfind(|l| l.name == name && l.from <= here && here < l.to);
                let Some(known) = known else {
                    return self.constants.get(&name).cloned().map(plain);
                };
                match &known.source {
                    Source::Typed(ty) => (*ty).clone(),
                    Source::Value(e) => match self.look(e, locals, deep) {
                        Some(ty) => ty,
                        None if is_made_empty(e) => {
                            let within = |at: usize| known.from <= at && at < known.to;
                            let first =
                                locals.put.iter().find(|(n, e)| *n == name && within(at(*e).start))?;
                            let inside = self.look(first.1, locals, deep)?;
                            syn::parse_quote!(Vec<#inside>)
                        }
                        None => return None,
                    },
                    Source::Element(e) => element(&self.look(e, locals, deep)?)?,
                    Source::Inside(e) => part(&self.look(e, locals, deep)?, 0)?,
                    Source::Field(of, name) => self.field(of, name)?.clone(),
                    Source::Unknown => return None,
                }
            }
            Expr::Field(f) => {
                let of = type_name(&self.look(&f.base, locals, deep)?)?;
                let syn::Member::Named(name) = &f.member else { return None };
                self.field(&of, &name.to_string())?.clone()
            }
            Expr::Index(i) => element(&self.look(&i.expr, locals, deep)?)?,
            Expr::Cast(c) => (*c.ty).clone(),
            Expr::Unary(u) => self.look(&u.expr, locals, deep)?,
            Expr::Binary(b) => match b.op {
                BinOp::Add(_) | BinOp::Sub(_) | BinOp::Mul(_) | BinOp::Div(_) | BinOp::Rem(_) => {
                    // A number that is written out has the type of the other one.
                    let known = |e: &Expr| self.look(e, locals, deep);
                    let left = known(&b.left);
                    match left.as_ref().is_none_or(|t| type_name(t).is_some_and(|n| n == NUMBER)) {
                        true => known(&b.right).or(left)?,
                        false => left?,
                    }
                }
                _ => return None,
            },
            Expr::Lit(l) => literal(&l.lit)?,
            Expr::Struct(s) => named(&s.path.segments.last()?.ident.to_string())?,
            Expr::Array(a) => {
                let (n, inside) = (a.elems.len(), a.elems.first().and_then(|e| self.look(e, locals, deep)));
                let inside = inside.unwrap_or(syn::parse_quote!(_));
                syn::parse_quote!([#inside; #n])
            }
            Expr::Macro(m) if m.mac.path.is_ident("vec") => {
                let inside = self.look(arguments(&m.mac)?.first()?, locals, deep)?;
                syn::parse_quote!(Vec<#inside>)
            }
            Expr::Call(c) => {
                let Expr::Path(p) = &*c.func else { return None };
                let mut names = p.path.segments.iter().rev().map(|s| s.ident.to_string());
                let (name, of) = (names.next()?, names.next().unwrap_or_default());
                if of == "mem" || name == "from" && matches!(of.as_str(), "VecDeque" | "BinaryHeap") {
                    return self.look(c.args.first()?, locals, deep);
                }
                let of = if of == "Self" { locals.of.clone() } else { of };
                own(self.returns.get(&(of.clone(), name))?, &of)
            }
            Expr::MethodCall(m) => {
                let on = self.look(&m.receiver, locals, deep)?;
                let of = type_name(&on).unwrap_or_default();
                if let Some(ty) = self.returns.get(&(of.clone(), m.method.to_string())) {
                    return Some(plain(own(ty, &of)));
                }
                match m.method.to_string().as_str() {
                    "max" | "min" | "abs" | "clamp" | "pow" | "signum" | "rem_euclid" | "div_euclid"
                    | "sqrt" | "floor" | "ceil" | "round"
                        if is_number(&on) =>
                    {
                        on
                    }
                    "as_deref" if part(&on, 0).and_then(|t| type_name(&t)).is_some_and(|n| n == "String") => {
                        syn::parse_quote!(Option<&str>)
                    }
                    "iter" | "iter_mut" | "into_iter" | "drain" | "rev" | "skip" | "take" | "clone"
                    | "as_ref" | "as_mut" | "as_deref" | "as_deref_mut" | "borrow" | "borrow_mut"
                    | "copied" | "cloned" | "filter" | "skip_while" | "take_while" | "inspect"
                    | "peekable" | "step_by" => on,
                    "unwrap" | "expect" | "unwrap_or_default" => part(&on, 0)?,
                    "get" | "get_mut" | "first" | "last" | "front" | "back" | "first_mut" | "last_mut"
                    | "front_mut" | "back_mut" | "pop" | "pop_front" | "pop_back" | "next" | "find"
                    | "min_by_key" | "max_by_key" | "min_by" | "max_by" => {
                        let inside = element(&on)?;
                        syn::parse_quote!(Option<#inside>)
                    }
                    "values" | "values_mut" | "into_values" => {
                        let inside = element(&on)?;
                        syn::parse_quote!(Vec<#inside>)
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some(plain(found))
    }
}

/// The type of a number that does not say which.
pub const NUMBER: &str = "number";

fn literal(l: &syn::Lit) -> Option<Type> {
    match l {
        syn::Lit::Int(n) if !n.suffix().is_empty() => named(n.suffix()),
        syn::Lit::Float(n) if !n.suffix().is_empty() => named(n.suffix()),
        syn::Lit::Int(_) | syn::Lit::Float(_) => named(NUMBER),
        syn::Lit::Bool(_) => named("bool"),
        syn::Lit::Char(_) => named("char"),
        syn::Lit::Str(_) => named("&str"),
        _ => None,
    }
}

/// Whether it is a list with nothing in it yet.
fn is_made_empty(e: &Expr) -> bool {
    let Expr::Call(c) = e else { return false };
    let Expr::Path(p) = &*c.func else { return false };
    let names: Vec<String> = p.path.segments.iter().map(|s| s.ident.to_string()).collect();
    let [of, name] = &names[..] else { return false };
    matches!(of.as_str(), "Vec" | "VecDeque" | "BinaryHeap") && (name == "new" || name == "with_capacity")
}

/// The type behind references and boxes.
fn plain(ty: Type) -> Type {
    match &ty {
        Type::Reference(r) => plain((*r.elem).clone()),
        Type::Paren(p) => plain((*p.elem).clone()),
        Type::Path(_) if type_name(&ty).is_some_and(|n| n == "Box" || n == "Rc") => {
            part(&ty, 0).map_or(ty, plain)
        }
        _ => ty,
    }
}

/// Whether it is one of Rust's own types for numbers.
pub fn is_number(ty: &Type) -> bool {
    const ALL: [&str; 12] =
        ["f32", "f64", "i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize"];
    type_name(ty).is_some_and(|n| ALL.contains(&n.as_str()))
}

fn named(name: &str) -> Option<Type> {
    syn::parse_str(name).ok()
}

/// `Self` as the type that it stands for.
fn own(ty: &Type, of: &str) -> Type {
    if type_name(ty).is_some_and(|n| n == "Self") { named(of).unwrap_or(ty.clone()) } else { ty.clone() }
}

/// The type that another one has between its brackets.
fn part(ty: &Type, n: usize) -> Option<Type> {
    let Type::Path(p) = ty else { return None };
    let syn::PathArguments::AngleBracketed(all) = &p.path.segments.last()?.arguments else { return None };
    let mut types = all.args.iter().filter_map(|a| match a {
        syn::GenericArgument::Type(ty) => Some(ty),
        _ => None,
    });
    types.nth(n).cloned()
}

/// `items` for `items.iter().enumerate().skip(1)`.
fn numbered(e: &Expr) -> Option<&Expr> {
    let Expr::MethodCall(m) = e else { return None };
    match m.method.to_string().as_str() {
        "enumerate" => Some(&m.receiver),
        "skip" | "take" | "rev" | "filter" | "skip_while" | "take_while" => numbered(&m.receiver),
        _ => None,
    }
}

/// What a list has, and the values of a map.
pub fn element(ty: &Type) -> Option<Type> {
    match ty {
        Type::Array(a) => Some((*a.elem).clone()),
        Type::Slice(s) => Some((*s.elem).clone()),
        _ => match type_name(ty)?.as_str() {
            "FxHashMap" | "IndexMap" | "BTreeMap" | "HashMap" => part(ty, 1),
            _ => part(ty, 0),
        },
    }
}

impl<'a> Locals<'a> {
    /// The type whose function it is.
    pub fn of(&self) -> &str {
        &self.of
    }

    /// Whether the name stands for a local at the place.
    pub fn has(&self, name: &str, place: usize) -> bool {
        self.all.iter().any(|l| l.name == name && l.from <= place && place < l.to)
    }

    /// Where what the name stands for at a place gets the name; that of a parameter is 0.
    pub fn begins(&self, name: &str, place: usize) -> usize {
        let known = self.all.iter().rfind(|l| l.name == name && l.from <= place && place < l.to);
        known.map_or(0, |l| l.from)
    }

    pub fn new(of: &str, sig: &'a syn::Signature, block: &'a syn::Block) -> Locals<'a> {
        let mut locals = Locals { of: of.to_string(), all: Vec::new(), put: Vec::new() };
        for input in &sig.inputs {
            if let syn::FnArg::Typed(p) = input
                && let Pat::Ident(name) = &*p.pat
            {
                locals.add(name.ident.to_string(), 0, Source::Typed(&p.ty));
            }
        }
        locals.visit_block(block);
        locals
    }

    /// Where the thing begins that has the name at a place in the text.
    pub fn known_from(&self, name: &str, here: usize) -> Option<usize> {
        let known = self.all.iter().rfind(|l| l.name == name && l.from <= here && here < l.to);
        known.map(|l| l.from)
    }

    fn add(&mut self, name: String, from: usize, source: Source<'a>) {
        self.all.push(Local { name, from, to: usize::MAX, source });
    }

    /// What `look` finds is there only until the place.
    fn within(&mut self, to: usize, look: impl FnOnce(&mut Self)) {
        let known = self.all.len();
        look(self);
        for l in &mut self.all[known..] {
            l.to = l.to.min(to);
        }
    }

    /// The names in a pattern, which stand for something from a place on.
    fn known(&mut self, pat: &'a Pat, from: usize, source: Source<'a>) {
        match (pat, source) {
            (Pat::Ident(name), source) => self.add(name.ident.to_string(), from, source),
            (Pat::Reference(r), source) => self.known(&r.pat, from, source),
            (Pat::Type(t), _) => self.known(&t.pat, from, Source::Typed(&t.ty)),
            (Pat::TupleStruct(t), Source::Value(e)) if t.path.is_ident("Some") && t.elems.len() == 1 => {
                self.known(&t.elems[0], from, Source::Inside(e));
            }
            // `for (name, value) in &map`
            (Pat::Tuple(t), Source::Element(e)) if t.elems.len() == 2 => {
                self.known(&t.elems[0], from, Source::Unknown);
                self.known(&t.elems[1], from, Source::Element(numbered(e).unwrap_or(e)));
            }
            (Pat::Struct(s), _) => {
                let of = s.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
                let of = if of == "Self" { self.of.clone() } else { of };
                for f in &s.fields {
                    let source = match &f.member {
                        syn::Member::Named(name) => Source::Field(of.clone(), name.to_string()),
                        syn::Member::Unnamed(_) => Source::Unknown,
                    };
                    self.known(&f.pat, from, source);
                }
            }
            (pat, _) => {
                struct Names(Vec<String>);
                impl<'e> Visit<'e> for Names {
                    fn visit_pat_ident(&mut self, p: &'e syn::PatIdent) {
                        self.0.push(p.ident.to_string());
                        visit::visit_pat_ident(self, p);
                    }
                }
                let mut names = Names(Vec::new());
                names.visit_pat(pat);
                names.0.into_iter().for_each(|n| self.add(n, from, Source::Unknown));
            }
        }
    }

    /// The names of a closure's parameters.
    fn given(&mut self, c: &'a syn::ExprClosure, on: Option<&'a Expr>) {
        self.within(at(c).end, |l| {
            let from = at(c).start;
            for p in &c.inputs {
                let source = on.filter(|_| c.inputs.len() == 1).map_or(Source::Unknown, Source::Element);
                l.known(p, from, source);
            }
            l.visit_expr(&c.body);
        });
    }
}

/// The methods that give a closure what a list or an option has.
const EACH: [&str; 26] = [
    "filter",
    "map",
    "any",
    "all",
    "for_each",
    "position",
    "find",
    "filter_map",
    "flat_map",
    "take_while",
    "skip_while",
    "min_by_key",
    "max_by_key",
    "retain",
    "retain_mut",
    "sort_by_key",
    "sort_unstable_by_key",
    "inspect",
    "partition",
    "find_map",
    "is_some_and",
    "is_none_or",
    "map_or",
    "map_or_else",
    "and_then",
    "map_while",
];

impl<'a> Visit<'a> for Locals<'a> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        self.within(at(b).end, |l| visit::visit_block(l, b));
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        visit::visit_local(self, l);
        let source = l.init.as_ref().map_or(Source::Unknown, |i| Source::Value(&i.expr));
        self.known(&l.pat, at(l).end, source);
    }

    fn visit_expr_for_loop(&mut self, f: &'a syn::ExprForLoop) {
        self.visit_expr(&f.expr);
        self.within(at(f).end, |l| {
            l.known(&f.pat, at(&f.body).start, Source::Element(&f.expr));
            l.visit_block(&f.body);
        });
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        self.within(at(&i.then_branch).end, |l| {
            l.visit_expr(&i.cond);
            l.visit_block(&i.then_branch);
        });
        if let Some((_, other)) = &i.else_branch {
            self.visit_expr(other);
        }
    }

    fn visit_expr_while(&mut self, w: &'a syn::ExprWhile) {
        self.within(at(w).end, |l| visit::visit_expr_while(l, w));
    }

    fn visit_expr_let(&mut self, l: &'a syn::ExprLet) {
        self.visit_expr(&l.expr);
        self.known(&l.pat, at(l).end, Source::Value(&l.expr));
    }

    fn visit_expr_match(&mut self, m: &'a syn::ExprMatch) {
        self.visit_expr(&m.expr);
        for a in &m.arms {
            self.within(at(a).end, |l| {
                l.known(&a.pat, at(a).start, Source::Value(&m.expr));
                a.guard.iter().for_each(|(_, g)| l.visit_expr(g));
                l.visit_expr(&a.body);
            });
        }
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        self.given(c, None);
    }

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        self.visit_expr(&m.receiver);
        let method = m.method.to_string();
        if let Expr::Path(p) = &*m.receiver
            && let Some(name) = p.path.get_ident()
            && let Some(put) = m.args.first().filter(|_| m.args.len() == 1)
            && matches!(method.as_str(), "push" | "push_back" | "push_front")
        {
            self.put.push((name.to_string(), put));
        }
        let each = EACH.contains(&method.as_str());
        for a in &m.args {
            match a {
                Expr::Closure(c) => self.given(c, each.then_some(&*m.receiver)),
                _ => self.visit_expr(a),
            }
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}
