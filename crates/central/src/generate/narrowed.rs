//! A function that is given everything and needs one part of it is given that part: `fn step(&mut
//! self, now: i32, requests: &mut [Request])` for one that takes the whole of the bank. What was
//! taken out of its place, so that the function could have the rest, stays where it is.

use super::edits::{At, Edits, at};
use super::syntax::{
    all_fields, all_functions, arguments, bare, is_assignment, is_name, names_in, parsed, type_name,
};
use super::typed::{Locals, Types, element};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use std::collections::{BTreeMap, BTreeSet};
use syn::{Expr, Pat, Stmt};

/// What was wrong with a function: that it takes a slice, or that it takes the part at all.
#[derive(Clone, Copy, PartialEq)]
pub enum Less {
    Whole,
    Nothing,
}

/// How a function takes its part.
#[derive(Clone, Copy, PartialEq)]
enum Form {
    /// A number and the like, by value.
    Value,
    /// A list as a slice, and a text as one.
    Slice,
    Loan,
}

/// A function, and the parameter of it that is everything.
struct Taker<'a> {
    param: &'a syn::PatType,
    name: String,
    of: String,
    changes: bool,
    fields: BTreeSet<String>,
    /// The functions that it gives all of it to.
    passes: BTreeSet<Key>,
    /// It needs all of it for something else.
    whole: bool,
    /// It does something with the part that a slice of it cannot.
    grows: bool,
}

/// A function, and which of its parameters: `self` does not count.
type Key = (String, usize);

/// Methods of a list or a text that need more than what is in it.
const GROWS: [&str; 21] = [
    "push",
    "pop",
    "insert",
    "remove",
    "clear",
    "truncate",
    "extend",
    "drain",
    "retain",
    "resize",
    "swap_remove",
    "append",
    "push_str",
    "dedup",
    "reserve",
    "clone",
    "entry",
    "split_off",
    "retain_mut",
    "extend_from_slice",
    "resize_with",
];

/// The program with such functions, if there are some, and which they are. `worlds` are the types
/// that hold everything.
pub fn narrowed(
    text: &str,
    worlds: &HashSet<String>,
    refused: &HashMap<String, Less>,
) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let types = Types::new(&file);
    let program = Program::new(&file, types);
    let mut takers = program.takers(worlds, refused);
    settle(&mut takers);
    // What a function calls its part must not be the name of something else in it.
    let clashes = |key: &Key, t: &Taker| {
        let (_, _, sig, block) = &program.functions[&key.0];
        let mut words = HashSet::new();
        names_in(sig.to_token_stream(), &mut words);
        names_in(block.to_token_stream(), &mut words);
        t.fields.iter().any(|f| words.contains(f))
    };
    loop {
        let known = takers.len();
        let gone: Vec<Key> = takers
            .iter()
            .filter(|(k, t)| t.fields.len() != 1 || clashes(k, t) || program.values.contains(&k.0))
            .map(|(k, _)| k.clone())
            .collect();
        gone.iter().for_each(|k| _ = takers.remove(k));
        settle(&mut takers);
        if takers.len() == known {
            break;
        }
    }
    if takers.is_empty() {
        return None;
    }
    let mut forms: HashMap<Key, Form> = HashMap::new();
    for (key, t) in &takers {
        let field = t.fields.first().expect("it has one");
        let ty = types_of(&program.types, &t.of, field)?;
        let kind = type_name(&ty).unwrap_or_default();
        let numbers =
            ["bool", "char", "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize", "f32", "f64"];
        let list = kind == "Vec" || kind == "String" && !t.changes;
        // What is a loan already is handed on as such.
        let lent = matches!(&ty, syn::Type::Reference(r) if r.mutability.is_none());
        let form = if (lent || numbers.contains(&kind.as_str())) && !t.changes {
            Form::Value
        } else if list && !t.grows && refused.get(&key.0) != Some(&Less::Whole) {
            Form::Slice
        } else {
            Form::Loan
        };
        forms.insert(key.clone(), form);
    }
    let mut edits = Edits::new(text);
    for (key, t) in &takers {
        let field = t.fields.first().expect("it has one");
        let ty = types_of(&program.types, &t.of, field)?;
        let shown = &text[at(&ty)];
        let inner = shown.strip_prefix("Vec<").and_then(|s| s.strip_suffix('>'));
        let code = match forms[key] {
            Form::Value => shown.replacen("&'static ", "&", 1),
            Form::Slice if shown == "String" => "&str".to_string(),
            Form::Slice => format!("&{}[{}]", if t.changes { "mut " } else { "" }, inner?),
            Form::Loan => format!("&{}{shown}", if t.changes { "mut " } else { "" }),
        };
        edits.instead(at(t.param), format!("{field}: {code}"));
    }
    for (function, (of, _, sig, block)) in &program.functions {
        let locals = Locals::new(of, sig, block);
        let mine = takers.iter().find(|(k, _)| k.0 == *function);
        let mut writer = Writer {
            text,
            program: &program,
            takers: &takers,
            forms: &forms,
            locals,
            mine: mine.map(|(k, t)| (t, forms[k])),
            edits: &mut edits,
        };
        writer.visit_block(block);
    }
    let changed = takers.keys().map(|k| k.0.clone()).collect();
    Some((edits.rendered(&(0..text.len())), changed))
}

/// The types that hold everything, for work on the porter: those with a list of things that have ids.
pub fn worlds(text: &str) -> HashSet<String> {
    let Some(file) = parsed(text) else { return HashSet::new() };
    let is_pool = |f: &syn::Field| {
        let of = element(&f.ty).and_then(|ty| type_name(&ty)).unwrap_or_default();
        [format!("struct {of}Id(usize)"), format!("type {of}Id = ")].iter().any(|id| text.contains(id))
    };
    all_fields(&file).filter(|(_, f)| f.iter().any(is_pool)).map(|(of, _)| of).collect()
}

/// The type of a field of the type that holds everything.
fn types_of(types: &Types, of: &str, field: &str) -> Option<syn::Type> {
    types.field(of, field).cloned()
}

/// Leaves only those whose needs are known, with all that the functions that they call need.
fn settle(takers: &mut BTreeMap<Key, Taker>) {
    loop {
        let mut again = false;
        let all: Vec<Key> = takers.keys().cloned().collect();
        for key in all {
            let t = &takers[&key];
            let of = |k: &Key| takers.get(k).map(|t| (t.fields.clone(), t.grows, t.changes));
            let passed: Option<Vec<_>> = t.passes.iter().map(of).collect();
            let Some(passed) = passed.filter(|_| !t.whole) else {
                takers.remove(&key);
                again = true;
                continue;
            };
            let t = takers.get_mut(&key).expect("it is there");
            let known = (t.fields.len(), t.grows);
            for (fields, grows, _) in passed {
                t.fields.extend(fields);
                t.grows |= grows;
            }
            again |= known != (t.fields.len(), t.grows);
        }
        if !again {
            return;
        }
    }
}

struct Program<'a> {
    functions: BTreeMap<String, (String, bool, &'a syn::Signature, &'a syn::Block)>,
    types: Types,
    /// The functions that are used as values, too.
    values: HashSet<String>,
    /// The lists that something else than a number finds an element of: `impl Index<RowId> for
    /// Vec<Row>`, which a slice of them does not have.
    by_id: HashMap<String, String>,
}

impl<'a> Program<'a> {
    fn new(file: &'a syn::File, types: Types) -> Program<'a> {
        let mut functions = BTreeMap::new();
        for (of, is_trait, sig, block) in all_functions(file) {
            let name =
                if is_trait { format!("{of}::{}@", sig.ident) } else { format!("{of}::{}", sig.ident) };
            functions.insert(name, (of, is_trait, sig, block));
        }
        let mut values = Values(HashSet::new());
        values.visit_file(file);
        let values = values.0;
        let is_value = |name: &str| {
            let (of, name) = name.split_once("::").unwrap_or(("", name));
            values.contains(name) && of.is_empty()
                || ["Self", of].iter().any(|of| values.contains(&format!("{of}::{name}")))
        };
        let values = functions.keys().filter(|name| is_value(name)).cloned().collect();
        let by_id = file.items.iter().filter_map(id_of).collect();
        Program { functions, types, values, by_id }
    }

    /// The functions that take everything.
    fn takers(&self, worlds: &HashSet<String>, refused: &HashMap<String, Less>) -> BTreeMap<Key, Taker<'a>> {
        let mut out = BTreeMap::new();
        for (function, (of, is_trait, sig, block)) in &self.functions {
            if *is_trait || refused.get(function) == Some(&Less::Nothing) {
                continue;
            }
            let typed = sig.inputs.iter().filter_map(|i| match i {
                syn::FnArg::Typed(t) => Some(t),
                syn::FnArg::Receiver(_) => None,
            });
            let mut found = typed.enumerate().filter_map(|(i, t)| {
                let Pat::Ident(name) = &*t.pat else { return None };
                let syn::Type::Reference(r) = &*t.ty else { return None };
                let ty = type_name(&r.elem).filter(|ty| worlds.contains(ty))?;
                let plain = matches!(&*r.elem, syn::Type::Path(p) if p.path.get_ident().is_some());
                (plain && r.lifetime.is_none())
                    .then(|| (i, t, name.ident.to_string(), ty, r.mutability.is_some()))
            });
            let Some((i, param, name, ty, changes)) = found.next() else { continue };
            let mut uses = Uses {
                program: self,
                locals: Locals::new(of, sig, block),
                name: name.clone(),
                fields: BTreeSet::new(),
                passes: BTreeSet::new(),
                whole: found.next().is_some(),
                grows: false,
            };
            uses.visit_block(block);
            let Uses { fields, passes, whole, grows, .. } = uses;
            let taker = Taker { param, name, of: ty, changes, fields, passes, whole, grows };
            out.insert((function.clone(), i), taker);
        }
        out
    }

    /// The function that a call goes to, and its arguments.
    fn called<'e>(&self, e: &'e Expr, locals: &Locals) -> Option<(String, Vec<&'e Expr>)> {
        match e {
            Expr::MethodCall(m) => {
                let name = m.method.to_string();
                let of = self.types.of(&m.receiver, locals).and_then(|ty| type_name(&ty));
                let direct = of.map(|of| format!("{of}::{name}")).filter(|n| self.functions.contains_key(n));
                let mut all =
                    self.functions.iter().filter(|(_, f)| f.2.ident == name && f.2.receiver().is_some());
                let only = all.next().filter(|_| all.next().is_none()).map(|(n, _)| n.clone());
                Some((direct.or(only)?, m.args.iter().collect()))
            }
            Expr::Call(c) => {
                let Expr::Path(p) = &*c.func else { return None };
                let names: Vec<String> = p.path.segments.iter().map(|s| s.ident.to_string()).collect();
                let name = match &names[..] {
                    [name] => format!("::{name}"),
                    [of, name] if of == "Self" => format!("{}::{name}", locals.of()),
                    [of, name] if of == "self" => format!("::{name}"),
                    [of, name] => format!("{of}::{name}"),
                    _ => return None,
                };
                let to = self.functions.get(&name)?;
                Some((name, c.args.iter().skip(usize::from(to.2.receiver().is_some())).collect()))
            }
            _ => None,
        }
    }
}

/// The type of the elements, and that of their ids, for `impl Index<RowId> for Vec<Row>`.
fn id_of(item: &syn::Item) -> Option<(String, String)> {
    let syn::Item::Impl(i) = item else { return None };
    let index = i.trait_.as_ref()?.1.segments.last().filter(|s| s.ident == "Index")?;
    let syn::PathArguments::AngleBracketed(id) = &index.arguments else { return None };
    let Some(syn::GenericArgument::Type(id)) = id.args.first() else { return None };
    Some((type_name(&element(&i.self_ty)?)?, type_name(id)?))
}

/// The names of functions that stand somewhere without being called, with the type that a method is
/// of. What is only a name can be that of a local, which a method never is.
struct Values(HashSet<String>);

impl<'a> Visit<'a> for Values {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Call(c) if matches!(&*c.func, Expr::Path(_)) => {
                c.args.iter().for_each(|a| self.visit_expr(a))
            }
            Expr::Path(p) => {
                let names: Vec<String> = p.path.segments.iter().map(|s| s.ident.to_string()).collect();
                match &names[..] {
                    [.., of, name] if !matches!(&of[..], "self" | "crate" | "super") => {
                        self.0.insert(format!("{of}::{name}"))
                    }
                    [.., name] => self.0.insert(name.clone()),
                    [] => false,
                };
            }
            Expr::Macro(m) => {
                arguments(&m.mac).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e))
            }
            _ => visit::visit_expr(self, e),
        }
    }
}

/// `all`, `&all` and `&mut *all` for the local that everything is in.
fn is_all(e: &Expr, name: &str) -> bool {
    match e {
        Expr::Reference(r) => is_all(&r.expr, name),
        Expr::Unary(u) => matches!(u.op, syn::UnOp::Deref(_)) && is_all(&u.expr, name),
        Expr::Paren(p) => is_all(&p.expr, name),
        e => is_name(e, name),
    }
}

/// The part that `all.part` is.
fn part_of(e: &Expr, name: &str) -> Option<String> {
    match bare(e) {
        Expr::Field(f) if is_name(&f.base, name) => match &f.member {
            syn::Member::Named(n) => Some(n.to_string()),
            syn::Member::Unnamed(_) => None,
        },
        _ => None,
    }
}

/// What a function does with everything.
struct Uses<'p, 'a> {
    program: &'p Program<'a>,
    locals: Locals<'a>,
    name: String,
    fields: BTreeSet<String>,
    passes: BTreeSet<Key>,
    whole: bool,
    grows: bool,
}

impl<'a> Visit<'a> for Uses<'_, 'a> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if let Some(field) = part_of(e, &self.name) {
            self.fields.insert(field);
            return;
        }
        if is_name(e, &self.name) {
            self.whole = true;
            return;
        }
        match e {
            Expr::MethodCall(m) if part_of(&m.receiver, &self.name).is_some() => {
                self.grows |= GROWS.iter().any(|g| m.method == g);
            }
            Expr::Assign(a) => self.grows |= part_of(&a.left, &self.name).is_some(),
            Expr::Call(c) => {
                let taken = |a: &Expr| matches!(a, Expr::Reference(r) if r.mutability.is_some() && part_of(&r.expr, &self.name).is_some());
                self.grows |= c.args.iter().any(taken);
            }
            _ => {}
        }
        if let Expr::Call(_) | Expr::MethodCall(_) = e {
            let args: Vec<&Expr> = match e {
                Expr::Call(c) => c.args.iter().collect(),
                Expr::MethodCall(m) => m.args.iter().collect(),
                _ => Vec::new(),
            };
            if args.iter().any(|a| is_all(a, &self.name)) {
                let Some((to, args)) = self.program.called(e, &self.locals) else {
                    self.whole = true;
                    return;
                };
                for (i, _) in args.iter().enumerate().filter(|(_, a)| is_all(a, &self.name)) {
                    self.passes.insert((to.clone(), i));
                }
                match e {
                    Expr::Call(c) => self.visit_expr(&c.func),
                    Expr::MethodCall(m) => self.visit_expr(&m.receiver),
                    _ => {}
                }
                for a in args {
                    if !is_all(a, &self.name) {
                        self.visit_expr(a);
                    }
                }
                return;
            }
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(args) => args.into_iter().for_each(|e| self.visit_expr(e)),
            None => {
                let mut words = HashSet::new();
                names_in(m.tokens.clone(), &mut words);
                self.whole |= words.contains(&self.name);
            }
        }
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.whole |= p.ident == self.name;
    }
}

/// Writes the calls and the uses of the parts.
struct Writer<'p, 'a, 'e, 't> {
    text: &'t str,
    program: &'p Program<'a>,
    takers: &'p BTreeMap<Key, Taker<'a>>,
    forms: &'p HashMap<Key, Form>,
    locals: Locals<'a>,
    mine: Option<(&'p Taker<'a>, Form)>,
    edits: &'e mut Edits<'t>,
}

impl Writer<'_, '_, '_, '_> {
    /// The part that the function is given, if the expression is it.
    fn given(&self, e: &Expr) -> Option<(String, bool, Form)> {
        let (t, form) = self.mine?;
        Some((part_of(e, &t.name)?, t.changes, form))
    }

    /// `rows[id.0]`: a slice does not find its elements by their ids.
    fn number_of(&mut self, index: &Expr) {
        let Some((t, Form::Slice)) = self.mine else { return };
        let of = t.fields.first().and_then(|f| self.program.types.field(&t.of, f));
        let id = of.and_then(element).and_then(|ty| type_name(&ty));
        let id = id.and_then(|of| self.program.by_id.get(&of));
        let ty = self.program.types.of(index, &self.locals).and_then(|ty| type_name(&ty));
        let place = matches!(index, Expr::Path(_) | Expr::Field(_) | Expr::MethodCall(_) | Expr::Index(_));
        if id.is_some() && place && (ty.is_none() || ty.as_ref() == id) {
            let end = at(index).end;
            self.edits.put(end..end, ".0");
        }
    }

    fn argument(&mut self, a: &Expr, key: &Key) {
        let (Some(to), Some(form)) = (self.takers.get(key), self.forms.get(key)) else { return };
        let field = to.fields.first().expect("it has one");
        let mut place = a;
        loop {
            place = match place {
                Expr::Reference(r) => &r.expr,
                Expr::Paren(p) => &p.expr,
                Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => &u.expr,
                _ => break,
            };
        }
        let code = match self.mine {
            Some((t, mine)) if is_name(place, &t.name) => match (form, mine) {
                (Form::Value, Form::Loan) => format!("*{field}"),
                _ => field.clone(),
            },
            _ => {
                let place = &self.text[at(place)];
                match form {
                    Form::Value => format!("{place}.{field}"),
                    _ if to.changes => format!("&mut {place}.{field}"),
                    _ => format!("&{place}.{field}"),
                }
            }
        };
        self.edits.instead(at(a), code);
    }
}

impl<'a> Visit<'a> for Writer<'_, 'a, '_, '_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if let Some((field, _, form)) = self.given(e) {
            let code = if form == Form::Value { field } else { format!("*{field}") };
            self.edits.instead(at(e), code);
            return;
        }
        match e {
            Expr::Reference(r) if self.given(&r.expr).is_some() => {
                let (field, changes, form) = self.given(&r.expr).expect("just asked");
                let code = match (form, r.mutability.is_some(), changes) {
                    (Form::Value, ..) => format!("&{field}"),
                    (_, true, _) => format!("&mut *{field}"),
                    (_, _, true) => format!("&*{field}"),
                    _ => field,
                };
                self.edits.instead(at(e), code);
                return;
            }
            Expr::ForLoop(f) => {
                if let Expr::Reference(r) = &*f.expr
                    && let Some((field, changes, _)) = self.given(&r.expr)
                {
                    let how = match (r.mutability.is_some(), changes) {
                        (true, _) => ".iter_mut()",
                        (_, true) => ".iter()",
                        _ => "",
                    };
                    self.edits.instead(at(&*f.expr), format!("{field}{how}"));
                    self.visit_block(&f.body);
                    return;
                }
            }
            Expr::Field(syn::ExprField { base, .. })
            | Expr::Index(syn::ExprIndex { expr: base, .. })
            | Expr::MethodCall(syn::ExprMethodCall { receiver: base, .. })
                if self.given(base).is_some() =>
            {
                let (field, ..) = self.given(base).expect("just asked");
                self.edits.instead(at(&**base), field);
                match e {
                    Expr::Index(i) => {
                        self.visit_expr(&i.index);
                        self.number_of(&i.index);
                    }
                    Expr::MethodCall(m) => m.args.iter().for_each(|a| self.visit_expr(a)),
                    _ => {}
                }
                return;
            }
            Expr::Binary(b) if is_assignment(&b.op) && self.given(&b.left).is_some() => {
                let (field, ..) = self.given(&b.left).expect("just asked");
                self.edits.instead(at(&*b.left), format!("*{field}"));
                self.visit_expr(&b.right);
                return;
            }
            Expr::Call(_) | Expr::MethodCall(_) => {
                if let Some((to, args)) = self.program.called(e, &self.locals) {
                    let taken = |i: usize| self.takers.contains_key(&(to.clone(), i));
                    let mine: Vec<(usize, &Expr)> =
                        args.iter().copied().enumerate().filter(|(i, _)| taken(*i)).collect();
                    if !mine.is_empty() {
                        match e {
                            Expr::MethodCall(m) => {
                                self.visit_expr(&m.receiver);
                            }
                            Expr::Call(c) => {
                                c.args
                                    .iter()
                                    .take(c.args.len() - args.len())
                                    .for_each(|a| self.visit_expr(a));
                            }
                            _ => {}
                        }
                        for (i, a) in args.iter().enumerate() {
                            if mine.iter().any(|(j, _)| *j == i) {
                                self.argument(a, &(to.clone(), i));
                            } else {
                                self.visit_expr(a);
                            }
                        }
                        return;
                    }
                }
            }
            _ => {}
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        for e in arguments(m).unwrap_or_default() {
            match self.given(e) {
                Some((field, ..)) => self.edits.instead(at(e), field),
                None => self.visit_expr(e),
            }
        }
    }
}

/// The functions that some of the program call.
pub fn called(text: &str, functions: &HashSet<String>) -> HashSet<String> {
    let Some(file) = parsed(text) else { return HashSet::new() };
    let program = Program::new(&file, Types::new(&file));
    let mut out = HashSet::new();
    for (of, _, sig, block) in functions.iter().filter_map(|f| program.functions.get(f)) {
        let mut calls = Calls { program: &program, locals: Locals::new(of, sig, block), found: Vec::new() };
        calls.visit_block(block);
        out.extend(calls.found);
    }
    out
}

struct Calls<'p, 'a> {
    program: &'p Program<'a>,
    locals: Locals<'a>,
    found: Vec<String>,
}

impl<'a> Visit<'a> for Calls<'_, 'a> {
    fn visit_expr(&mut self, e: &'a Expr) {
        self.found.extend(self.program.called(e, &self.locals).map(|c| c.0));
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).unwrap_or_default().into_iter().for_each(|e| self.visit_expr(e));
    }
}

/// `let mut all = std::mem::take(&mut self.all); for x in &mut all { .. } self.all = all;` without
/// taking it out: the program, and the functions where it was. Those of `refused` stay as they are.
pub fn in_place(text: &str, refused: &HashMap<String, Less>) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    for (of, _, sig, block) in all_functions(&file) {
        let function = format!("{of}::{}", sig.ident);
        if refused.contains_key(&function) {
            continue;
        }
        let mut blocks = Blocks(Vec::new());
        blocks.visit_block(block);
        for b in blocks.0 {
            for i in 0..b.stmts.len() {
                if left_there(text, &b.stmts[i..], &mut edits) {
                    changed.insert(function.clone());
                }
            }
        }
    }
    (!changed.is_empty()).then(|| (edits.rendered(&(0..text.len())), changed))
}

struct Blocks<'a>(Vec<&'a syn::Block>);

impl<'a> Visit<'a> for Blocks<'a> {
    fn visit_block(&mut self, b: &'a syn::Block) {
        self.0.push(b);
        visit::visit_block(self, b);
    }
}

fn left_there(text: &str, stmts: &[Stmt], edits: &mut Edits) -> bool {
    let Some(Stmt::Local(l)) = stmts.first() else { return false };
    let (Pat::Ident(name), Some(init)) = (&l.pat, &l.init) else { return false };
    let Expr::Call(c) = &*init.expr else { return false };
    if &text[at(&*c.func)] != "std::mem::take" {
        return false;
    }
    let Some(Expr::Reference(taken)) = c.args.first() else { return false };
    let place = &text[at(&*taken.expr)];
    let name = name.ident.to_string();
    let back = stmts.iter().position(|s| match s {
        Stmt::Expr(Expr::Assign(a), _) => is_name(&a.right, &name) && &text[at(&*a.left)] == place,
        _ => false,
    });
    let Some(back) = back else { return false };
    let between = &stmts[1..back];
    let start = at(&stmts[0]).end;
    let end = at(&stmts[back]).start;
    if text[start..end].contains(place) {
        return false;
    }
    let mut uses = Named { name: &name, found: Vec::new(), other: false };
    between.iter().for_each(|s| uses.visit_stmt(s));
    if uses.other || uses.found.is_empty() {
        return false;
    }
    if uses.found.len() == 1 {
        edits.without(whole_line(text, at(&stmts[0])));
        edits.instead(uses.found[0].clone(), place);
    } else {
        edits.instead(at(&stmts[0]), format!("let {name} = &mut {place};"));
        uses.found.iter().for_each(|u| {
            // `&mut all` is `all` now.
            let before = text[..u.start].trim_end_matches("mut ").trim_end_matches('&').len();
            let lent = text[before..u.start].starts_with('&');
            if lent {
                edits.instead(before..u.end, name.clone());
            }
        });
    }
    edits.without(whole_line(text, at(&stmts[back])));
    true
}

/// The statement with what stands before it in its line.
fn whole_line(text: &str, part: At) -> At {
    let start = text[..part.start].trim_end_matches(' ').len();
    start..part.end
}

/// Where a local is named, and whether that is somewhere in the arguments of a macro that nothing
/// is known of.
struct Named<'n> {
    name: &'n str,
    found: Vec<At>,
    other: bool,
}

impl<'a> Visit<'a> for Named<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if is_name(e, self.name) {
            self.found.push(at(e));
        }
        visit::visit_expr(self, e);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        let mut words = HashSet::new();
        names_in(m.tokens.clone(), &mut words);
        self.other |= words.contains(self.name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_method_with_the_name_of_a_local_takes_its_part() {
        let types = "struct RowId(usize); struct Row { n: i32 } struct Cell { row: RowId }
             impl Index<RowId> for Vec<Row> { type Output = Row; fn index(&self, id: RowId) -> &Row { &self[id.0] } }
             struct All { rows: Vec<Row>, cells: Vec<Cell> }";
        let more =
            "impl All { fn show(&self, i: usize) { let size = self.cells[i].size(self); print(size); } }";
        let old = format!(
            "{types} impl Cell {{ fn size(&self, all: &All) -> i32 {{ all.rows[self.row].n }} }} {more}"
        );
        let (new, changed) = narrowed(&old, &worlds(&old), &HashMap::new()).expect("it needs one part");
        assert!(new.contains("fn size(&self, rows: &[Row]) -> i32 { rows[self.row.0].n }"), "{new}");
        assert!(new.contains("self.cells[i].size(&self.rows)"), "{new}");
        assert_eq!(changed, HashSet::from(["Cell::size".to_string()]));
        // One that is used as a value keeps what it takes.
        let value = format!("{old} fn main() {{ each(Cell::size); }}");
        assert_eq!(narrowed(&value, &worlds(&value), &HashMap::new()), None);
    }
}
