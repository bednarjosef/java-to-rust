//! What nothing uses. All kinds of a thing are given what one of them needs; once each has a function of
//! its own, the others take what they never look at. Such a parameter goes, with what the callers give for
//! it, and so do a function that does nothing, a value that nothing reads and a look at a place that comes
//! to nothing. `let _ = ready && self.start();` says no more than `if ready { self.start(); }`.

mod aliases;
mod constructors;

use super::edits::{At, Edits, at};
use super::syntax::{arguments, bare, names_in, parsed, times_alone, type_name};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Block, Expr, FnArg, Pat, ReturnType, Stmt};

/// How often what is gone leaves something else unused, at most.
const ROUNDS: usize = 20;

/// Methods of the library that only look, or make something new of what is there.
const QUIET: [&str; 84] = [
    "abs",
    "all",
    "and_then",
    "any",
    "as_array",
    "as_bool",
    "as_bytes",
    "as_deref",
    "as_f64",
    "as_i32",
    "as_i64",
    "as_object",
    "as_ref",
    "as_slice",
    "as_str",
    "borrow",
    "bytes",
    "ceil",
    "chain",
    "chars",
    "clamp",
    "clone",
    "cloned",
    "collect",
    "contains",
    "contains_key",
    "copied",
    "count",
    "ends_with",
    "enumerate",
    "filter",
    "filter_map",
    "find",
    "find_map",
    "first",
    "flat_map",
    "flatten",
    "floor",
    "fold",
    "get",
    "into",
    "into_iter",
    "is_empty",
    "is_none",
    "is_none_or",
    "is_null",
    "is_some",
    "is_some_and",
    "iter",
    "keys",
    "last",
    "len",
    "map",
    "map_or",
    "map_or_else",
    "max",
    "min",
    "ok",
    "or",
    "or_else",
    "position",
    "pow",
    "rev",
    "round",
    "signum",
    "skip",
    "split",
    "sqrt",
    "starts_with",
    "step_by",
    "sum",
    "take",
    "then",
    "then_some",
    "to_owned",
    "to_string",
    "to_vec",
    "trim",
    "unwrap",
    "unwrap_or",
    "unwrap_or_default",
    "unwrap_or_else",
    "values",
    "zip",
];

/// Library methods that change what they are called on, or do something else. A method of the program
/// can have such a name as well.
const LOUD: [&str; 30] = [
    "append",
    "clear",
    "drain",
    "entry",
    "extend",
    "flush",
    "get_or_insert_with",
    "insert",
    "join",
    "lock",
    "next",
    "pop",
    "pop_back",
    "pop_front",
    "push",
    "push_back",
    "push_front",
    "push_str",
    "read_line",
    "remove",
    "replace",
    "retain",
    "send",
    "set",
    "sort",
    "sort_by",
    "swap",
    "truncate",
    "write",
    "write_all",
];

/// The program without that, and the functions that are not as they were. Those of `refused` stay.
pub fn unused(
    text: &str,
    support: Option<&str>,
    refused: &HashSet<String>,
) -> Option<(String, HashSet<String>)> {
    let helpers = support
        .and_then(parsed)
        .map(|file| Program::new(&file, &Helpers::default()).helpers())
        .unwrap_or_default();
    let mut now: Option<String> = None;
    let mut changed = HashSet::new();
    let mut idling: Option<Idling> = None;
    for step in [aliases::aliases, constructors::constructors] {
        for _ in 0..ROUNDS {
            let before = now.as_deref().unwrap_or(text);
            let Some((new, more)) = step(before, &helpers, refused) else { break };
            changed.extend(more);
            now = Some(new);
        }
    }
    for _ in 0..ROUNDS {
        let before = now.as_deref().unwrap_or(text);
        let Some((new, more)) = once(before, &helpers, refused, &mut idling) else { break };
        changed.extend(more);
        now = Some(new);
    }
    Some((now?, changed))
}

fn once(
    text: &str,
    helpers: &Helpers,
    refused: &HashSet<String>,
    idling: &mut Option<Idling>,
) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let program = Program::new(&file, helpers);
    let (calls, named) = called(&program, &file);
    let stays = |i: usize| refused.contains(&program.functions[i].key());
    let fixed: HashSet<usize> = calls.iter().filter(|c| stays(c.within)).map(|c| c.to).chain(named).collect();
    let idling = idling.get_or_insert_with(|| {
        let called: HashSet<usize> = calls.iter().map(|c| c.to).collect();
        let functions = program.functions.iter().enumerate();
        let functions = functions.filter(|(i, _)| !called.contains(i)).map(|(_, f)| f.key()).collect();
        Idling { functions, types: never_named(&file) }
    });
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    // Where a call that goes is.
    let mut gone: Vec<At> = Vec::new();
    for (i, f) in program.functions.iter().enumerate() {
        if fixed.contains(&i) || stays(i) || f.of_trait || f.sig.ident == "main" {
            continue;
        }
        let here: Vec<&Call> = calls.iter().filter(|c| c.to == i).collect();
        let idle = f.block.stmts.is_empty() && matches!(f.sig.output, ReturnType::Default);
        if here.is_empty() {
            // What asked a failure for a part of it may take it apart now.
            if idling.functions.contains(&f.key()) && f.of != "Error" {
                continue;
            }
            // What called it is gone.
            edits.without(f.at.clone());
            changed.insert(f.key());
            continue;
        }
        // What is still done where such a function is called.
        let left = |c: &Call| {
            c.alone
                .as_ref()
                .filter(|_| c.sure && c.on.is_none_or(|on| is_place(on) || program.is_quiet(on, &c.of)))?;
            let loud = c.args.iter().filter(|a| !program.is_quiet(a, &c.of));
            loud.map(|a| program.alone(a, &c.of, text)).collect::<Option<Vec<String>>>()
        };
        if idle && here.iter().all(|c| left(c).is_some()) {
            for c in &here {
                if gone.iter().any(|g| within(&c.at, g)) {
                    continue;
                }
                let left = left(c).unwrap_or_default().join(" ");
                match c.alone.clone() {
                    Some(Alone::Statement(whole)) if left.is_empty() => edits.without(whole),
                    Some(Alone::Statement(whole)) => edits.instead(whole, left),
                    _ => edits.instead(c.at.clone(), format!("{{{left}}}")),
                }
                gone.push(c.at.clone());
                changed.insert(program.functions[c.within].key());
            }
            edits.without(f.at.clone());
            changed.insert(f.key());
            continue;
        }
        let own = usize::from(f.sig.receiver().is_some());
        for (n, input) in f.sig.inputs.iter().enumerate().skip(own) {
            let FnArg::Typed(param) = input else { continue };
            let Pat::Ident(name) = &*param.pat else { continue };
            let given = |c: &Call| -> Option<At> {
                let a = c.args.get(n + c.args.len() - f.sig.inputs.len())?;
                program.is_quiet(a, &c.of).then(|| at(*a))
            };
            if times_alone(f.block.to_token_stream(), &name.ident) > 0
                || here
                    .iter()
                    .any(|c| c.args.len() + own < f.sig.inputs.len() || c.args.len() > f.sig.inputs.len())
                || !here.iter().all(|c| given(c).is_some())
            {
                continue;
            }
            edits.put(with_comma(text, at(input)), "");
            changed.insert(f.key());
            for c in &here {
                if let Some(a) = given(c) {
                    edits.instead(with_comma(text, a), "");
                    changed.insert(program.functions[c.within].key());
                }
            }
        }
    }
    for f in &program.functions {
        let key = f.key();
        if !refused.contains(&key) && !changed.contains(&key) {
            let mut idle = Idle { program: &program, of: &f.of, text, edits: &mut edits, found: false };
            idle.visit_block(f.block);
            if idle.found {
                changed.insert(key);
            }
        }
    }
    (!changed.is_empty()).then(|| (without_empty(edits.rendered(&(0..text.len())), idling), changed))
}

/// The calls of the program's functions, and those functions that something else than a plain call names.
fn called<'a>(program: &Program<'a>, file: &syn::File) -> (Vec<Call<'a>>, HashSet<usize>) {
    let mut calls: Vec<Call> = Vec::new();
    let mut named: HashSet<usize> = HashSet::new();
    for (i, f) in program.functions.iter().enumerate() {
        let locals = Locals::new(&f.of, f.sig, f.block);
        let mut look =
            Calls { program, locals: &locals, within: i, found: Vec::new(), named: HashSet::new() };
        look.visit_block(f.block);
        calls.extend(look.found);
        named.extend(look.named);
    }
    let mut elsewhere = Elsewhere { program, named: &mut named };
    file.items.iter().for_each(|i| elsewhere.visit_item(i));
    (calls, named)
}

fn within(a: &At, b: &At) -> bool {
    b.start <= a.start && a.end <= b.end
}

/// The part of a list, up to the next one.
fn with_comma(text: &str, part: At) -> At {
    let rest = text[part.end..].trim_start();
    let rest = rest.strip_prefix(',').map_or(&text[part.end..], str::trim_start);
    part.start..text.len() - rest.len()
}

/// The program without the functions that no part of it has the name of any more, such as the method that
/// lends a kind of thing for a change after the last change has gone.
pub fn uncalled(text: &str) -> Option<String> {
    let mut now: Option<String> = None;
    loop {
        let before = now.as_deref().unwrap_or(text);
        let Some(new) = without_uncalled(before) else { return now };
        now = Some(new);
    }
}

fn without_uncalled(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let mut times: HashMap<&str, usize> = HashMap::new();
    let words = text.split(|c: char| !c.is_alphanumeric() && c != '_');
    words.for_each(|word| *times.entry(word).or_default() += 1);
    let uncalled = |sig: &syn::Signature| {
        let name = sig.ident.to_string();
        name != "main" && times.get(name.as_str()) == Some(&1)
    };
    let mut edits = Edits::new(text);
    let mut found = false;
    let mut out = |part: At| {
        edits.without(part);
        found = true;
    };
    for item in &file.items {
        match item {
            syn::Item::Fn(f) if uncalled(&f.sig) => out(at(f)),
            syn::Item::Impl(i) if i.trait_.is_none() => {
                let of = |i: &syn::ImplItem| match i {
                    syn::ImplItem::Fn(f) if uncalled(&f.sig) => Some(at(f)),
                    _ => None,
                };
                let gone: Vec<At> = i.items.iter().filter_map(of).collect();
                if gone.len() == i.items.len() {
                    out(at(i));
                } else {
                    gone.into_iter().for_each(&mut out);
                }
            }
            _ => {}
        }
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// What was never called or named in the first place, which is not this step's business.
struct Idling {
    functions: HashSet<String>,
    types: HashSet<String>,
}

/// The types and constants that nothing names but what goes with them.
fn never_named(file: &syn::File) -> HashSet<String> {
    let mut known: HashSet<String> = HashSet::new();
    let mut words: Vec<(Option<String>, HashSet<String>)> = Vec::new();
    for item in &file.items {
        let of = named_by(item);
        if !matches!(item, syn::Item::Impl(_)) {
            known.extend(of.clone());
        }
        let mut named = HashSet::new();
        names_in(item.to_token_stream(), &mut named);
        words.push((of, named));
    }
    let mut gone: HashSet<String> = HashSet::new();
    loop {
        let named = |name: &String| {
            let counts = |of: &Option<String>| of.as_ref().is_none_or(|of| of != name && !gone.contains(of));
            words.iter().any(|(of, words)| counts(of) && words.contains(name))
        };
        let more: Vec<String> =
            known.iter().filter(|of| !gone.contains(*of) && !named(of)).cloned().collect();
        if more.is_empty() {
            return gone;
        }
        gone.extend(more);
    }
}

/// The type or constant that the item is, or is about.
fn named_by(item: &syn::Item) -> Option<String> {
    match item {
        syn::Item::Impl(i) => type_name(&i.self_ty),
        syn::Item::Struct(syn::ItemStruct { ident, .. })
        | syn::Item::Enum(syn::ItemEnum { ident, .. })
        | syn::Item::Const(syn::ItemConst { ident, .. }) => Some(ident.to_string()),
        _ => None,
    }
}

/// The program without the types and constants that nothing names any more, and without `impl`
/// blocks that have become empty.
fn without_empty(text: String, idling: &Idling) -> String {
    let Some(file) = parsed(&text) else { return text };
    let mut gone = never_named(&file);
    gone.retain(|name| !idling.types.contains(name));
    let mut edits = Edits::new(&text);
    let mut found = false;
    for item in &file.items {
        let empty = matches!(item, syn::Item::Impl(i) if i.trait_.is_none() && i.items.is_empty());
        if empty || named_by(item).is_some_and(|of| gone.contains(&of)) {
            edits.without(at(item));
            found = true;
        }
    }
    if found { edits.rendered(&(0..text.len())) } else { text }
}

/// What code outside of functions names: a constant can keep a function, or have what one gives.
struct Elsewhere<'p, 'a> {
    program: &'p Program<'a>,
    named: &'p mut HashSet<usize>,
}

impl<'e> Visit<'e> for Elsewhere<'_, '_> {
    fn visit_item_fn(&mut self, _: &'e syn::ItemFn) {}

    fn visit_impl_item_fn(&mut self, _: &'e syn::ImplItemFn) {}

    fn visit_expr_path(&mut self, p: &'e syn::ExprPath) {
        self.named.extend(self.program.by_path(p, ""));
    }

    fn visit_expr_method_call(&mut self, m: &'e syn::ExprMethodCall) {
        self.named.extend(self.program.by_name.get(&m.method.to_string()).into_iter().flatten());
        visit::visit_expr_method_call(self, m);
    }

    fn visit_macro(&mut self, m: &'e syn::Macro) {
        let mut words = HashSet::new();
        names_in(m.tokens.clone(), &mut words);
        self.named.extend(words.iter().filter_map(|w| self.program.by_name.get(w)).flatten());
    }
}

struct Function<'a> {
    of: String,
    of_trait: bool,
    sig: &'a syn::Signature,
    block: &'a Block,
    at: At,
}

impl Function<'_> {
    fn key(&self) -> String {
        format!("{}::{}", self.of, self.sig.ident)
    }
}

/// What the program uses of the support library.
#[derive(Default)]
struct Helpers {
    /// Its functions that change nothing and say nothing.
    quiet: HashSet<String>,
    /// Its types with something to do at the end of a value.
    ends: HashSet<String>,
}

struct Program<'a> {
    types: Types,
    functions: Vec<Function<'a>>,
    by_name: HashMap<String, Vec<usize>>,
    /// The structs and enums.
    own: HashSet<String>,
    /// The methods of the program's traits.
    of_traits: HashSet<String>,
    /// The functions that change nothing and say nothing.
    quiet: HashSet<usize>,
    helpers: &'a Helpers,
    /// The types with something to do at the end of a value.
    ends: HashSet<String>,
    /// The constants that are whole numbers.
    numbers: HashMap<String, i128>,
    /// The fields that hold all objects of a class, each at the number it was given, `units: Vec<Unit>`
    /// where there is a `UnitId`.
    pools: HashSet<String>,
}

/// The number that is written there.
fn whole_number(e: &Expr) -> Option<i128> {
    match e {
        Expr::Unary(syn::ExprUnary { op: syn::UnOp::Neg(_), expr, .. }) => whole_number(expr).map(|n| -n),
        Expr::Lit(syn::ExprLit { lit: syn::Lit::Int(n), .. }) => n.base10_parse().ok(),
        _ => None,
    }
}

/// The names of fields that are pools wherever a struct has such a field.
fn pools(file: &syn::File, own: &HashSet<String>) -> HashSet<String> {
    let structs = file.items.iter().filter_map(|i| match i {
        syn::Item::Struct(s) => Some(s),
        _ => None,
    });
    let (mut pools, mut others) = (HashSet::new(), HashSet::new());
    for f in structs.flat_map(|s| &s.fields) {
        let Some(name) = &f.ident else { continue };
        let ty = f.ty.to_token_stream().to_string().replace(' ', "");
        let of = ty.strip_prefix("Vec<").and_then(|t| t.strip_suffix('>'));
        let to = if of.is_some_and(|of| own.contains(&format!("{of}Id"))) { &mut pools } else { &mut others };
        to.insert(name.to_string());
    }
    pools.retain(|name| !others.contains(name));
    pools
}

/// `self.units[i]`: whoever is called there has been found before.
fn is_place(e: &Expr) -> bool {
    match e {
        Expr::Path(_) | Expr::Lit(_) => true,
        Expr::Field(f) => is_place(&f.base),
        Expr::Index(i) => is_place(&i.expr) && is_place(&i.index),
        _ => false,
    }
}

impl<'a> Program<'a> {
    fn new(file: &'a syn::File, helpers: &'a Helpers) -> Program<'a> {
        let mut functions = Vec::new();
        let (mut own, mut of_traits, mut ends) = (HashSet::new(), HashSet::new(), HashSet::new());
        for item in &file.items {
            match item {
                syn::Item::Fn(f) => functions.push(Function {
                    of: String::new(),
                    of_trait: false,
                    sig: &f.sig,
                    block: &f.block,
                    at: at(f),
                }),
                syn::Item::Impl(i) => {
                    let of = type_name(&i.self_ty).unwrap_or_default();
                    if i.trait_.as_ref().is_some_and(|(_, of, _)| of.is_ident("Drop")) {
                        ends.insert(of.clone());
                    }
                    for f in &i.items {
                        if let syn::ImplItem::Fn(f) = f {
                            functions.push(Function {
                                of: of.clone(),
                                of_trait: i.trait_.is_some(),
                                sig: &f.sig,
                                block: &f.block,
                                at: at(f),
                            });
                        }
                    }
                }
                syn::Item::Struct(syn::ItemStruct { ident, .. })
                | syn::Item::Enum(syn::ItemEnum { ident, .. }) => {
                    own.insert(ident.to_string());
                }
                syn::Item::Trait(t) => {
                    of_traits.extend(t.items.iter().filter_map(|i| match i {
                        syn::TraitItem::Fn(f) => Some(f.sig.ident.to_string()),
                        _ => None,
                    }));
                }
                _ => {}
            }
        }
        let numbers = file.items.iter().filter_map(|i| match i {
            syn::Item::Const(c) => Some((c.ident.to_string(), whole_number(&c.expr)?)),
            _ => None,
        });
        let numbers = numbers.collect();
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, f) in functions.iter().enumerate() {
            by_name.entry(f.sig.ident.to_string()).or_default().push(i);
        }
        let types = Types::new(file);
        let pools = pools(file, &own);
        let mut program = Program {
            types,
            functions,
            by_name,
            own,
            of_traits,
            quiet: HashSet::new(),
            helpers,
            ends,
            numbers,
            pools,
        };
        // Where something can change behind a loan, no function tells by its signature that it changes
        // nothing.
        let mut words = HashSet::new();
        names_in(file.to_token_stream(), &mut words);
        if ["RefCell", "Cell", "Mutex", "RwLock"].iter().any(|w| words.contains(*w))
            || words.iter().any(|w| w.starts_with("Atomic"))
        {
            return program;
        }
        program.quiet = (0..program.functions.len()).collect();
        loop {
            let less: HashSet<usize> =
                program.quiet.iter().copied().filter(|i| program.only_looks(*i)).collect();
            if less.len() == program.quiet.len() {
                return program;
            }
            program.quiet = less;
        }
    }

    /// What the program is as the support library of another one.
    fn helpers(&self) -> Helpers {
        let free = self.quiet.iter().map(|i| &self.functions[*i]).filter(|f| f.of.is_empty());
        Helpers { quiet: free.map(|f| f.sig.ident.to_string()).collect(), ends: self.ends.clone() }
    }

    /// Whether the function changes nothing and says nothing, as far as is known of those that it calls.
    fn only_looks(&self, i: usize) -> bool {
        let f = &self.functions[i];
        let changes = |input: &FnArg| input.to_token_stream().to_string().contains("mut ");
        if f.of_trait
            || self.ends.contains(&f.of)
            || self.has_end(&f.sig.output)
            || f.sig.inputs.iter().any(changes)
        {
            return false;
        }
        let mut loud = Loud { program: self, of: &f.of, found: false };
        loud.visit_block(f.block);
        !loud.found
    }

    /// The functions that the path can be about. None is one of the library's.
    fn by_path(&self, p: &syn::ExprPath, of: &str) -> Option<usize> {
        let mut names = p.path.segments.iter().rev().map(|s| s.ident.to_string());
        let (name, class) = (names.next()?, names.next());
        let class = match class {
            Some(c) if c == "Self" => of.to_string(),
            Some(c) if c == "self" => String::new(),
            c => c.unwrap_or_default(),
        };
        self.by_name.get(&name)?.iter().copied().find(|i| self.functions[*i].of == class)
    }

    /// Whether the condition compares two numbers that are known, and holds.
    fn holds(&self, e: &Expr) -> bool {
        let Expr::Binary(b) = e else { return false };
        let number = |e: &Expr| -> Option<i128> {
            match bare(e) {
                Expr::Path(p) => self.numbers.get(&p.path.get_ident()?.to_string()).copied(),
                e => whole_number(e),
            }
        };
        let (Some(left), Some(right)) = (number(&b.left), number(&b.right)) else { return false };
        match b.op {
            syn::BinOp::Lt(_) => left < right,
            syn::BinOp::Le(_) => left <= right,
            syn::BinOp::Gt(_) => left > right,
            syn::BinOp::Ge(_) => left >= right,
            syn::BinOp::Eq(_) => left == right,
            syn::BinOp::Ne(_) => left != right,
            _ => false,
        }
    }

    /// Whether something can happen where the value ends, as with a guard.
    fn has_end(&self, code: &dyn ToTokens) -> bool {
        let mut words = HashSet::new();
        names_in(code.to_token_stream(), &mut words);
        words.iter().any(|w| self.ends.contains(w) || self.helpers.ends.contains(w))
    }

    /// The program's functions that the call can be one of, by its name and what it gives.
    fn methods(&self, m: &syn::ExprMethodCall) -> Vec<usize> {
        let all = self.by_name.get(&m.method.to_string()).into_iter().flatten().copied();
        all.filter(|i| self.functions[*i].sig.inputs.len() == m.args.len() + 1).collect()
    }

    fn gives_only(&self, b: &Block, of: &str) -> bool {
        match &b.stmts[..] {
            [] => true,
            [Stmt::Expr(e, None)] => self.is_quiet(e, of),
            _ => false,
        }
    }

    /// Whether nothing but its value comes of the expression.
    fn is_quiet(&self, e: &Expr, of: &str) -> bool {
        let quiet = |e: &Expr| self.is_quiet(e, of);
        match e {
            Expr::Path(_) | Expr::Lit(_) | Expr::Closure(_) => true,
            Expr::Field(f) => quiet(&f.base),
            // A place that is not there ends the program, and so does a division by 0.
            Expr::Index(i) => {
                quiet(&i.expr)
                    && (matches!(&*i.index, Expr::Lit(_)) || self.is_pool(&i.expr) && quiet(&i.index))
            }
            Expr::Reference(r) => quiet(&r.expr),
            Expr::Unary(u) => quiet(&u.expr),
            Expr::Cast(c) => quiet(&c.expr),
            Expr::Paren(p) => quiet(&p.expr),
            Expr::Binary(b) => {
                let divides = matches!(b.op, syn::BinOp::Div(_) | syn::BinOp::Rem(_));
                !super::syntax::is_assignment(&b.op)
                    && quiet(&b.left)
                    && if divides { matches!(&*b.right, Expr::Lit(_)) } else { quiet(&b.right) }
            }
            Expr::Tuple(t) => t.elems.iter().all(quiet),
            Expr::Array(a) => a.elems.iter().all(quiet),
            Expr::Range(r) => r.start.iter().chain(&r.end).all(|e| quiet(e)),
            Expr::Struct(s) => s.fields.iter().all(|f| quiet(&f.expr)) && s.rest.iter().all(|e| quiet(e)),
            Expr::If(i) => {
                let otherwise = i.else_branch.iter().all(|(_, e)| quiet(e));
                quiet(&i.cond) && self.gives_only(&i.then_branch, of) && otherwise
            }
            Expr::Let(l) => quiet(&l.expr),
            Expr::Block(b) => self.gives_only(&b.block, of),
            Expr::Match(m) => {
                let arms = &m.arms;
                quiet(&m.expr) && arms.iter().all(|a| a.guard.iter().all(|(_, e)| quiet(e)) && quiet(&a.body))
            }
            Expr::Macro(m) => {
                // What the program says never happens is no reason to look.
                ["format", "vec", "matches", "unreachable"].iter().any(|n| m.mac.path.is_ident(n))
                    && arguments(&m.mac).is_some_and(|args| args.into_iter().all(quiet))
            }
            Expr::Call(c) => {
                let Expr::Path(p) = &*c.func else { return false };
                let made = p
                    .path
                    .segments
                    .last()
                    .is_some_and(|s| s.ident.to_string().starts_with(char::is_uppercase));
                let looks = self.by_path(p, of).is_some_and(|i| self.quiet.contains(&i));
                // `Rc::clone(&row)`
                let copies = p.path.segments.len() == 2
                    && p.path.segments[0].ident == "Rc"
                    && ["clone", "new"].iter().any(|n| p.path.segments[1].ident == n);
                let helps =
                    p.path.get_ident().is_some_and(|name| self.helpers.quiet.contains(&name.to_string()));
                (made || looks || copies || helps) && c.args.iter().all(quiet)
            }
            Expr::MethodCall(m) => {
                let name = m.method.to_string();
                let taken = name == "take" && m.args.is_empty();
                let known = match &self.methods(m)[..] {
                    _ if taken || LOUD.contains(&name.as_str()) => false,
                    [] => QUIET.contains(&name.as_str()),
                    all => all.iter().all(|i| self.quiet.contains(i)) && !self.of_traits.contains(&name),
                };
                known
                    && quiet(&m.receiver)
                    && m.args.iter().all(|a| match a {
                        Expr::Closure(c) => quiet(&c.body),
                        _ => quiet(a),
                    })
            }
            _ => false,
        }
    }

    /// Whether the place is a pool: whoever has the number of an object finds it there.
    fn is_pool(&self, e: &Expr) -> bool {
        matches!(e, Expr::Field(syn::ExprField { member: syn::Member::Named(name), .. })
            if self.pools.contains(&name.to_string()))
    }

    /// `if ready { self.start(); }` for the value of `ready && self.start()`.
    fn alone(&self, e: &Expr, of: &str, text: &str) -> Option<String> {
        match e {
            Expr::Reference(r) => self.alone(&r.expr, of, text),
            Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_)) => {
                let then = self.alone(bare(&b.right), of, text)?;
                Some(format!("if {} {{ {then} }}", &text[at(&*b.left)]))
            }
            Expr::MethodCall(m) => {
                let all = self.methods(m);
                (!all.is_empty() && all.iter().all(|i| self.gives_little(*i)))
                    .then(|| format!("{};", &text[at(e)]))
            }
            Expr::Call(c) => {
                let Expr::Path(p) = &*c.func else { return None };
                let one = self.by_path(p, of)?;
                self.gives_little(one).then(|| format!("{};", &text[at(e)]))
            }
            _ => None,
        }
    }

    /// Whether what the function gives says nothing of a failure, and holds nothing back.
    fn gives_little(&self, i: usize) -> bool {
        match &self.functions[i].sig.output {
            ReturnType::Default => true,
            ReturnType::Type(_, ty) => {
                let ty = ty.to_token_stream().to_string();
                !["Result", "Guard", "Ref", "mut "].iter().any(|w| ty.contains(w))
            }
        }
    }
}

/// Whether there is something in a function that anybody but its caller can notice.
struct Loud<'p, 'a> {
    program: &'p Program<'a>,
    of: &'p str,
    found: bool,
}

impl<'e> Visit<'e> for Loud<'_, '_> {
    fn visit_macro(&mut self, m: &'e syn::Macro) {
        let quiet = ["format", "vec", "matches", "unreachable"].iter().any(|n| m.path.is_ident(n));
        match arguments(m) {
            Some(args) if quiet => args.into_iter().for_each(|e| self.visit_expr(e)),
            _ => self.found |= !(quiet && m.path.is_ident("unreachable")),
        }
    }

    fn visit_expr_call(&mut self, c: &'e syn::ExprCall) {
        let Expr::Path(p) = bare(&c.func) else {
            self.found = true;
            return;
        };
        let last = p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
        self.found |= match self.program.by_path(p, self.of) {
            Some(i) => !self.program.quiet.contains(&i),
            None => {
                let first = p.path.segments[0].ident.to_string();
                !(self.program.helpers.quiet.contains(&first)
                    || last.starts_with(char::is_uppercase)
                    || ["Rc", "Vec", "String", "FxHashMap", "FxHashSet", "Some"].contains(&first.as_str()))
            }
        };
        visit::visit_expr_call(self, c);
    }

    fn visit_expr_method_call(&mut self, m: &'e syn::ExprMethodCall) {
        let name = m.method.to_string();
        self.found |= self.program.of_traits.contains(&name)
            || match &self.program.methods(m)[..] {
                // What the library changes, the function has to own: it borrows nothing to change it.
                [] => ["flush", "join", "lock", "read_line", "send", "set", "write", "write_all"]
                    .contains(&name.as_str()),
                all => !all.iter().all(|i| self.program.quiet.contains(i)),
            };
        visit::visit_expr_method_call(self, m);
    }
}

/// How a call stands by itself, for nothing but what it does.
#[derive(Clone)]
enum Alone {
    Statement(At),
    /// All that an arm of a `match` does.
    Arm,
}

struct Call<'a> {
    to: usize,
    /// The function that it is in, and the type of that.
    within: usize,
    of: String,
    at: At,
    /// What a method is called on.
    on: Option<&'a Expr>,
    args: Vec<&'a Expr>,
    alone: Option<Alone>,
    /// Whether it is that function for certain, and not one of the library's that has its name.
    sure: bool,
}

struct Calls<'p, 'a> {
    program: &'p Program<'a>,
    locals: &'p Locals<'a>,
    within: usize,
    found: Vec<Call<'a>>,
    named: HashSet<usize>,
}

impl<'a> Calls<'_, 'a> {
    fn call(&mut self, e: &'a Expr, alone: Option<Alone>) {
        let program = self.program;
        let of = program.functions[self.within].of.clone();
        let mut sure = true;
        let (to, on, args) = match e {
            Expr::Call(c) => {
                let to = match &*c.func {
                    Expr::Path(p) if !self.is_local(p) => program.by_path(p, &of),
                    other => {
                        self.visit_expr(other);
                        None
                    }
                };
                (to, None, &c.args)
            }
            Expr::MethodCall(m) => {
                let (to, certain) = self.method(m).unzip();
                sure = certain.unwrap_or(false);
                (to, Some(&*m.receiver), &m.args)
            }
            _ => return self.visit_expr(e),
        };
        on.into_iter().chain(args).for_each(|e| self.visit_expr(e));
        if let Some(to) = to {
            let args = args.iter().collect();
            self.found.push(Call { to, within: self.within, of, at: at(e), on, args, alone, sure });
        }
    }

    fn is_local(&self, p: &syn::ExprPath) -> bool {
        p.path.get_ident().is_some_and(|name| self.locals.has(&name.to_string(), at(p).start))
    }

    /// The function that is called, if it is one of the program's. Those that it could be, but is
    /// perhaps not, stay as they are.
    fn method(&mut self, m: &syn::ExprMethodCall) -> Option<(usize, bool)> {
        let program = self.program;
        let all = program.by_name.get(&m.method.to_string())?;
        let ty = program.types.of(&m.receiver, self.locals);
        if let Some(of) = ty.as_ref().and_then(type_name) {
            let of = if of == "Self" { program.functions[self.within].of.clone() } else { of };
            let found = all.iter().copied().find(|i| program.functions[*i].of == of);
            if found.is_none() && program.own.contains(&of) {
                self.named.extend(all);
            }
            return found.map(|i| (i, true));
        }
        match program.methods(m)[..] {
            [one] if all.len() == 1 => Some((one, false)),
            _ => {
                self.named.extend(all);
                None
            }
        }
    }
}

impl<'a> Visit<'a> for Calls<'_, 'a> {
    fn visit_expr(&mut self, e: &'a Expr) {
        match e {
            Expr::Call(_) | Expr::MethodCall(_) => self.call(e, None),
            Expr::Path(p) if !self.is_local(p) => {
                self.named.extend(self.program.by_path(p, &self.program.functions[self.within].of));
            }
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_stmt(&mut self, s: &'a Stmt) {
        match s {
            Stmt::Expr(e @ (Expr::Call(_) | Expr::MethodCall(_)), _) => {
                self.call(e, Some(Alone::Statement(at(s))))
            }
            _ => visit::visit_stmt(self, s),
        }
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        a.guard.iter().for_each(|(_, e)| self.visit_expr(e));
        match &*a.body {
            e @ (Expr::Call(_) | Expr::MethodCall(_)) => self.call(e, Some(Alone::Arm)),
            e => self.visit_expr(e),
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        match arguments(m) {
            Some(args) => args.into_iter().for_each(|e| self.visit_expr(e)),
            None => {
                let mut words = HashSet::new();
                names_in(m.tokens.clone(), &mut words);
                self.named.extend(words.iter().filter_map(|w| self.program.by_name.get(w)).flatten());
            }
        }
    }
}

/// The stretches of lists that code looks at, from the outside in.
#[derive(Default)]
struct Looks<'e>(Vec<&'e syn::ExprIndex>);

impl<'e> Visit<'e> for Looks<'e> {
    fn visit_expr_index(&mut self, i: &'e syn::ExprIndex) {
        let whole = |r: &syn::ExprRange| r.start.is_none() && r.end.is_none();
        if matches!(&*i.index, Expr::Range(r) if !whole(r)) {
            self.0.push(i);
        }
        visit::visit_expr_index(self, i);
    }

    fn visit_expr_closure(&mut self, _: &'e syn::ExprClosure) {}
}

/// Leaves out what is worked out for nothing.
struct Idle<'p, 't, 'e> {
    program: &'p Program<'e>,
    of: &'p str,
    text: &'t str,
    edits: &'p mut Edits<'t>,
    found: bool,
}

impl Idle<'_, '_, '_> {
    /// What is left of a value that nothing reads: a look at an element or a stretch of a list, which
    /// ends the program where there is none. The next statement can do the same.
    fn failing(&self, e: &Expr, then: &[Stmt]) -> String {
        let mut looks = Looks::default();
        looks.visit_expr(e);
        if let Expr::Index(i) = bare(e) {
            looks.0.insert(0, i);
        }
        let next = then.iter().find(|s| self.less(s, &[]).is_none_or(|new| !new.is_empty()));
        let next = next.map(|s| s.to_token_stream().to_string()).unwrap_or_default();
        looks.0.retain(|i| !next.contains(&i.to_token_stream().to_string()));
        match looks.0.first() {
            Some(i) => {
                let lent = if matches!(*i.index, Expr::Range(_)) { "&" } else { "" };
                format!("_ = {lent}{};", &self.text[at(*i)])
            }
            None => String::new(),
        }
    }

    /// What to write instead of the statement, if it is for nothing.
    fn less(&self, s: &Stmt, then: &[Stmt]) -> Option<String> {
        let quiet = |e: &Expr| self.program.is_quiet(e, self.of);
        match s {
            Stmt::Local(l) => {
                let init = l.init.as_ref().filter(|i| i.diverge.is_none())?;
                let pat = if let Pat::Type(t) = &l.pat { &*t.pat } else { &l.pat };
                let for_nothing = match pat {
                    Pat::Wild(_) => true,
                    Pat::Ident(p) if p.subpat.is_none() => {
                        if then.iter().any(|s| times_alone(s.to_token_stream(), &p.ident) > 0) {
                            return None;
                        }
                        p.ident.to_string().starts_with('_')
                    }
                    _ => return None,
                };
                if quiet(&init.expr) && !self.program.has_end(&init.expr) {
                    return Some(self.failing(&init.expr, then));
                }
                self.program.alone(bare(&init.expr), self.of, self.text).filter(|_| for_nothing)
            }
            // What the constants of the program say is so.
            Stmt::Macro(m) if m.mac.path.is_ident("assert") => {
                let holds = arguments(&m.mac)?.first().is_some_and(|e| self.program.holds(e));
                holds.then(String::new)
            }
            Stmt::Expr(Expr::If(i), _) => {
                (i.then_branch.stmts.is_empty() && i.else_branch.is_none() && quiet(&i.cond))
                    .then(String::new)
            }
            Stmt::Expr(Expr::ForLoop(l), _) => (l.body.stmts.is_empty() && quiet(&l.expr)).then(String::new),
            Stmt::Expr(Expr::Block(b), _) if b.label.is_none() && b.block.stmts.is_empty() => {
                Some(String::new())
            }
            Stmt::Expr(Expr::Path(_) | Expr::Block(_), _) => None,
            Stmt::Expr(e, Some(_)) => (quiet(e) && !e.to_token_stream().to_string().contains(". unwrap ()"))
                .then(|| self.failing(e, then)),
            _ => None,
        }
    }
}

impl<'a> Visit<'a> for Idle<'_, '_, '_> {
    fn visit_block(&mut self, b: &'a Block) {
        for (i, s) in b.stmts.iter().enumerate() {
            // What a block ends with is what it gives.
            let gives = |e: &Expr| match e {
                Expr::If(i) => i.else_branch.is_some(),
                Expr::Block(b) => !b.block.stmts.is_empty(),
                Expr::ForLoop(_) => false,
                _ => true,
            };
            let last = i + 1 == b.stmts.len() && matches!(s, Stmt::Expr(e, None) if gives(e));
            match self.less(s, &b.stmts[i + 1..]).filter(|_| !last) {
                Some(new) if new.is_empty() => self.edits.without(at(s)),
                Some(new) => self.edits.instead(at(s), new),
                None => {
                    self.visit_stmt(s);
                    continue;
                }
            }
            self.found = true;
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }
}

#[cfg(test)]
mod tests {
    use super::{uncalled, unused};
    use hashbrown::HashSet;

    #[test]
    fn what_nobody_calls_goes() {
        let text = "impl Block { fn text(&self) -> &Text { &self.0 } fn text_mut(&mut self) -> &mut Text { &mut self.0 } } \
                    impl Text { fn clear(&mut self) { self.reset() } } fn reset() {} fn main() { block.text(); }";
        let new = "impl Block { fn text(&self) -> &Text { &self.0 }  }   fn main() { block.text(); }";
        assert_eq!(uncalled(text).as_deref(), Some(new));
        assert_eq!(uncalled(new), None);
    }

    fn check(text: &str, new: &str) {
        let plain = |text: &str| text.split_whitespace().collect::<String>();
        let found = unused(text, None, &HashSet::new()).map_or(text.to_string(), |(new, _)| new);
        assert_eq!(plain(&found), plain(new), "{found}");
    }

    #[test]
    fn a_look_into_a_pool() {
        let types = "struct UnitId(usize); struct Unit { run: Kind } enum Kind { Idle, Run(i32) }
             struct World { units: Vec<Unit>, sizes: Vec<i32> }
             impl Unit { fn run(&self) -> i32 { match self.run { Kind::Run(n) => n, _ => unreachable!() } } }";
        let more = "fn main() { let world = World::new(); world.step(UnitId(0)); println!(\"{}\", world.units[1].run()); }";
        check(
            &format!(
                "{types} impl World {{ fn step(&self, id: UnitId) {{
                     self.units[id].run(); self.sizes[id.0]; println!(\"{{}}\", id.0); }} }} {more}"
            ),
            &format!(
                "{types} impl World {{ fn step(&self, id: UnitId) {{
                     self.sizes[id.0]; println!(\"{{}}\", id.0); }} }} {more}"
            ),
        );
    }

    #[test]
    fn parameters() {
        check(
            "struct Clock { at: i32 }
             impl Clock {
                 fn run(&mut self, id: usize, holder: usize) {
                     match id { 0 => self.tick(id, holder), _ => self.ring(id, holder) }
                 }
                 fn tick(&mut self, id: usize, _holder: usize) { self.at += id as i32; }
                 fn ring(&mut self, _id: usize, _holder: usize) { self.at = 0; }
             }
             fn main() { let mut clock = Clock { at: 0 }; let holder = 4; clock.run(1, holder + 1); }",
            "struct Clock { at: i32 }
             impl Clock {
                 fn run(&mut self, id: usize, ) {
                     match id { 0 => self.tick(id, ), _ => self.ring() }
                 }
                 fn tick(&mut self, id: usize, ) { self.at += id as i32; }
                 fn ring(&mut self, ) { self.at = 0; }
             }
             fn main() { let mut clock = Clock { at: 0 }; clock.run(1, ); }",
        );
    }

    #[test]
    fn parameters_that_have_to_stay() {
        // What gives the value does something, and a function that is kept as a value has its type.
        let text = "struct Clock { at: i32 }
             impl Clock {
                 fn next(&mut self) -> i32 { self.at += 1; self.at }
                 fn show(&self, _n: i32) { println!(\"{}\", self.at); }
             }
             fn odd(_n: &i32) -> bool { true }
             fn main() {
                 let mut clock = Clock { at: 0 };
                 let n = clock.next();
                 clock.show(clock.next());
                 println!(\"{}\", [n].iter().filter(|n| odd(n)).count() + [n].iter().map(odd).count());
             }";
        check(text, text);
    }

    #[test]
    fn functions_that_do_nothing() {
        check(
            "struct Unit { id: i32 }
             impl Unit { fn hears(&self, _n: i32) {} }
             struct All { units: Vec<Unit>, n: i32 }
             impl All {
                 fn count(&self) -> i32 { self.n + 1 }
                 fn go(&mut self, i: usize) {
                     if self.n > 3 { self.units[i].hears(self.count()); }
                     match i { 0 => self.units[0].hears(1), _ => self.n = 2 }
                     self.units[i].hears(2);
                 }
             }",
            "struct Unit { id: i32 }
             struct All { units: Vec<Unit>, n: i32 }
             impl All {
                 fn go(&mut self, i: usize) {
                     match i { 0 => {}, _ => self.n = 2 }
                 }
             }",
        );
    }

    #[test]
    fn values_that_nothing_reads() {
        check(
            "struct Gate { on: bool, all: Vec<i32> }
             impl Gate {
                 fn is_on(&self) -> bool { self.on }
                 fn start(&mut self) -> bool { self.on = true; self.on }
                 fn go(&mut self, i: usize) -> i32 {
                     let _ = self.is_on() && i > 2;
                     let _ = i > 2 && self.start();
                     let _was = self.start();
                     self.all[i];
                     let had = self.all.len();
                     self.all[i]
                 }
             }",
            "struct Gate { on: bool, all: Vec<i32> }
             impl Gate {
                 fn start(&mut self) -> bool { self.on = true; self.on }
                 fn go(&mut self, i: usize) -> i32 {
                     if i > 2 { self.start(); }
                     self.start();
                     self.all[i];
                     self.all[i]
                 }
             }",
        );
    }
}
