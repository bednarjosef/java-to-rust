//! What every caller of a function reads from the same place for it, it reads itself: `self.relocate(x, y)`
//! for `self.relocate(self.grid.width, self.grid.height, x, y)`, with `let width = self.grid.width;` in it.

use super::edits::{At, Edits, at};
use super::spared::is_one;
use super::syntax::{all_functions, arguments, bare, names_in, parsed, times_alone, type_name};
use super::typed::{Locals, Types};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Expr, FnArg, Member, Pat};

/// How often what a function reads itself leads to another one that does, at most.
const ROUNDS: usize = 4;

/// Methods of the library that only look at what they are called on, or take out what is in it.
const LOOKS: [&str; 5] = ["as_deref", "as_ref", "expect", "len", "unwrap"];

/// Methods of the library that change what they are called on.
const CHANGES: [&str; 9] = [
    "as_deref_mut",
    "as_mut",
    "get_or_insert",
    "get_or_insert_with",
    "insert",
    "iter_mut",
    "replace",
    "take",
    "swap",
];

/// The program with such functions, and those that are not as they were. Those of `refused` stay.
pub fn itself(text: &str, refused: &HashSet<String>) -> Option<(String, HashSet<String>)> {
    let mut now: Option<String> = None;
    let mut changed = HashSet::new();
    for _ in 0..ROUNDS {
        let Some((new, more)) = once(now.as_deref().unwrap_or(text), refused) else { break };
        changed.extend(more);
        now = Some(new);
    }
    Some((now?, changed))
}

struct Function<'a> {
    of: String,
    of_trait: bool,
    sig: &'a syn::Signature,
    block: &'a syn::Block,
}

impl Function<'_> {
    fn key(&self) -> String {
        format!("{}::{}", self.of, self.sig.ident)
    }

    /// Whether it cannot change anything that it is given.
    fn only_looks(&self) -> bool {
        self.sig.inputs.iter().all(|p| match p {
            FnArg::Receiver(r) => r.mutability.is_none(),
            FnArg::Typed(t) => !t.ty.to_token_stream().to_string().contains("& mut"),
        })
    }
}

fn once(text: &str, refused: &HashSet<String>) -> Option<(String, HashSet<String>)> {
    let file = parsed(text)?;
    let functions: Vec<Function> = all_functions(&file)
        .map(|(of, of_trait, sig, block)| Function { of, of_trait, sig, block })
        .collect();
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, f) in functions.iter().enumerate() {
        by_name.entry(f.sig.ident.to_string()).or_default().push(i);
    }
    let types = Types::new(&file);
    let mut calls = Calls {
        functions: &functions,
        by_name: &by_name,
        types: &types,
        within: None,
        locals: None,
        found: Vec::new(),
        named: HashSet::new(),
        written: HashSet::new(),
    };
    file.items.iter().for_each(|i| calls.visit_item(i));
    for (i, f) in functions.iter().enumerate() {
        calls.within = Some(i);
        calls.locals = Some(Locals::new(&f.of, f.sig, f.block));
        calls.visit_block(f.block);
    }
    let looks: HashSet<&String> = by_name
        .iter()
        .filter(|(_, all)| all.iter().all(|i| only_gives(&functions[*i])))
        .map(|(name, _)| name)
        .collect();
    let program = Program { looks, written: calls.written };
    let mut edits = Edits::new(text);
    let mut changed = HashSet::new();
    let mut shorter: Vec<(&Call, Vec<usize>)> = Vec::new();
    for (i, f) in functions.iter().enumerate() {
        let here: Vec<&Call> = calls.found.iter().filter(|c| c.to == i).collect();
        let stays = |f: &Function| refused.contains(&f.key());
        if f.of_trait
            || here.is_empty()
            || calls.named.contains(&i)
            || stays(f)
            || here.iter().any(|c| stays(&functions[c.within]))
        {
            continue;
        }
        let on = usize::from(f.sig.receiver().is_some());
        let params: Vec<&syn::PatType> = f
            .sig
            .inputs
            .iter()
            .filter_map(|p| if let FnArg::Typed(t) = p { Some(t) } else { None })
            .collect();
        if here.iter().any(|c| c.args.len() != params.len()) {
            continue;
        }
        let names: Vec<Option<&syn::PatIdent>> =
            params.iter().map(|p| if let Pat::Ident(p) = &*p.pat { Some(p) } else { None }).collect();
        let mut gone: Vec<(usize, String)> = Vec::new();
        // What those that go are read from.
        let mut needed: HashSet<String> = HashSet::new();
        for (n, name) in names.iter().enumerate() {
            let Some(name) = name.filter(|p| p.by_ref.is_none() && p.subpat.is_none()) else { continue };
            if needed.contains(&name.ident.to_string()) || named_loan(&params[n].ty) {
                continue;
            }
            let given = |c: &Call| -> Option<Place> {
                let known = names.iter().enumerate().filter(|(m, _)| *m != n);
                let known = known.filter(|(m, _)| gone.iter().all(|(g, _)| g != m));
                let known = known.filter_map(|(m, name)| Some((bare(c.args[m]), name.as_ref()?)));
                let mut roots: Vec<(String, String)> = known
                    .filter(|(e, _)| is_place(e))
                    .map(|(e, name)| (e.to_token_stream().to_string(), name.ident.to_string()))
                    .collect();
                if let Some(on) = c.on {
                    roots.insert(0, (bare(on).to_token_stream().to_string(), "self".to_string()));
                }
                let read = Read { program: &program, within: &functions[c.within], roots };
                read.place(c.args[n], true)
            };
            let Some(place) = given(here[0]) else { continue };
            if here[1..].iter().any(|c| given(c).as_ref() != Some(&place)) {
                continue;
            }
            let itself = f.only_looks()
                && !place.lent
                && place.simple
                && name.mutability.is_none()
                && is_one(&f.block.stmts, &name.ident)
                && said_plainly(f.block, &name.ident)
                && (place.fields == 1 || times_alone(f.block.to_token_stream(), &name.ident) == 1);
            if itself {
                let name = name.ident.to_string();
                super::syntax::renamed(f.block.to_token_stream(), &name, &place.text, &mut edits);
                gone.push((n, String::new()));
            } else {
                gone.push((n, format!("\nlet {} = {};", text[at(name)].trim(), place.text)));
            }
            needed.extend(place.roots);
        }
        if gone.is_empty() {
            continue;
        }
        let kept: Vec<usize> = (0..params.len()).filter(|n| gone.iter().all(|(g, _)| g != n)).collect();
        let left = f.sig.inputs.iter().take(on).map(at).chain(kept.iter().map(|n| at(params[*n])));
        let left: Vec<&str> = left.map(|p| &text[p]).collect();
        edits.instead(inside(&f.sig.paren_token.span), left.join(", "));
        let start = f.block.brace_token.span.open().byte_range().end;
        let lets: String = gone.into_iter().map(|(_, l)| l).collect();
        if !lets.is_empty() {
            edits.put(start..start, lets);
        }
        changed.insert(f.key());
        changed.extend(here.iter().map(|c| functions[c.within].key()));
        shorter.extend(here.iter().map(|c| (*c, kept.clone())));
    }
    if shorter.is_empty() {
        return None;
    }
    // One in the values of another is shorter first.
    shorter.sort_by_key(|(c, _)| std::cmp::Reverse(c.whole.start));
    for (call, kept) in shorter {
        let args: Vec<String> = kept.iter().map(|i| edits.rendered(&at(call.args[*i]))).collect();
        edits.instead(call.whole.clone(), args.join(", "));
    }
    Some((edits.rendered(&(0..text.len())), changed))
}

/// What is between the brackets.
fn inside(brackets: &proc_macro2::extra::DelimSpan) -> At {
    brackets.open().byte_range().end..brackets.close().byte_range().start
}

/// Whether it is a name, or a part of what has one.
fn is_place(e: &Expr) -> bool {
    match e {
        Expr::Path(p) => p.path.get_ident().is_some_and(|i| i.to_string().starts_with(char::is_lowercase)),
        Expr::Field(f) => is_place(bare(&f.base)),
        Expr::Index(i) => is_place(bare(&i.expr)),
        _ => false,
    }
}

/// Whether what it gives can be lent as long as it.
fn named_loan(ty: &syn::Type) -> bool {
    ty.to_token_stream().to_string().contains('\'')
}

/// Whether the name is in no text that is filled in, and in no function in the function.
fn said_plainly(block: &syn::Block, name: &syn::Ident) -> bool {
    struct Look<'a>(&'a syn::Ident, bool);
    impl<'a> Visit<'a> for Look<'_> {
        fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
            self.1 &= times_alone(c.to_token_stream(), self.0) == 0;
        }

        fn visit_macro(&mut self, m: &'a syn::Macro) {
            let whole = m.tokens.to_string();
            self.1 &= !whole.contains(&format!("{{{}", self.0));
            arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
        }
    }
    let mut look = Look(name, true);
    look.visit_block(block);
    look.1
}

/// Whether the function does nothing but give a part of what it is a method of.
fn only_gives(f: &Function) -> bool {
    struct Look(bool);
    impl<'a> Visit<'a> for Look {
        fn visit_expr(&mut self, e: &'a Expr) {
            self.0 &= match e {
                Expr::MethodCall(m) => m.args.is_empty() && LOOKS.iter().any(|n| m.method == n),
                Expr::Path(_)
                | Expr::Field(_)
                | Expr::Index(_)
                | Expr::Reference(_)
                | Expr::Match(_)
                | Expr::Block(_)
                | Expr::Macro(_) => true,
                _ => false,
            };
            visit::visit_expr(self, e);
        }

        fn visit_macro(&mut self, m: &'a syn::Macro) {
            self.0 &= ["panic", "unreachable"].iter().any(|n| m.path.is_ident(n));
        }
    }
    if f.sig.inputs.len() != 1 || f.sig.receiver().is_none() || !f.only_looks() || f.of_trait {
        return false;
    }
    let mut look = Look(true);
    look.visit_block(f.block);
    look.0
}

struct Program<'p> {
    /// Methods that only give a part of what they are called on.
    looks: HashSet<&'p String>,
    /// The fields that something changes.
    written: HashSet<String>,
}

/// Where a value is, as the function that needs it has to say it.
struct Place {
    text: String,
    /// Whether only a loan of it is given.
    lent: bool,
    /// Whether it is nothing but fields of something, and how many.
    simple: bool,
    fields: usize,
    /// The names that it begins with.
    roots: HashSet<String>,
}

impl PartialEq for Place {
    fn eq(&self, other: &Place) -> bool {
        self.text == other.text && self.lent == other.lent
    }
}

/// Reads what a caller gives in the words of the function that it calls.
struct Read<'p, 'a> {
    program: &'p Program<'p>,
    within: &'p Function<'a>,
    /// What the function is given, and what it calls that.
    roots: Vec<(String, String)>,
}

impl Read<'_, '_> {
    fn place(&self, e: &Expr, whole: bool) -> Option<Place> {
        if let Expr::Reference(r) = e {
            let inner = self.place(&r.expr, false).filter(|p| whole && r.mutability.is_none() && !p.lent)?;
            return Some(Place { text: format!("&{}", inner.text), lent: true, ..inner });
        }
        let said = e.to_token_stream().to_string();
        // What is handed over twice is no part of itself.
        if let Some((_, name)) = self.roots.iter().find(|(root, _)| !whole && *root == said) {
            let roots = HashSet::from([name.clone()]);
            return Some(Place { text: name.clone(), lent: false, simple: true, fields: 0, roots });
        }
        match e {
            Expr::Paren(p) => self.place(&p.expr, whole),
            Expr::Field(f) => {
                let base = self.place(&f.base, false)?;
                let Member::Named(name) = &f.member else { return None };
                Some(Place { text: format!("{}.{name}", base.text), fields: base.fields + 1, ..base })
            }
            Expr::Index(i) => {
                let base = self.place(&i.expr, false)?;
                let index = self.place(&i.index, false)?;
                let roots = base.roots.union(&index.roots).cloned().collect();
                let text = format!("{}[{}]", base.text, index.text);
                Some(Place { text, simple: false, roots, ..base })
            }
            Expr::MethodCall(m) if m.args.is_empty() => {
                let name = m.method.to_string();
                if !LOOKS.contains(&&*name) && !self.program.looks.contains(&name) {
                    return None;
                }
                let base = self.place(&m.receiver, false)?;
                Some(Place { text: format!("{}.{name}()", base.text), simple: false, ..base })
            }
            Expr::Path(p) => {
                let value = self.value(&p.path.get_ident()?.to_string())?;
                let place = self.place(value, false)?;
                // What the caller can change is not the same any more, maybe.
                let fine = self.within.only_looks() || place.simple && self.is_fixed(value);
                (fine && place.fields > 0).then_some(place)
            }
            _ => None,
        }
    }

    /// Whether nothing changes a field of the place.
    fn is_fixed(&self, e: &Expr) -> bool {
        if self.program.written.contains("self") {
            return false;
        }
        match e {
            Expr::Field(f) => {
                !self.program.written.contains(&f.member.to_token_stream().to_string())
                    && self.is_fixed(&f.base)
            }
            Expr::Paren(p) => self.is_fixed(&p.expr),
            Expr::Path(p) => p.path.is_ident("self"),
            _ => false,
        }
    }

    /// What a name of the caller stands for, if that is the same everywhere in it.
    fn value(&self, name: &str) -> Option<&Expr> {
        let mut names = Names { name, bound: HashMap::new(), value: None, changing: HashSet::new() };
        for p in &self.within.sig.inputs {
            if let FnArg::Typed(t) = p {
                names.visit_pat(&t.pat);
            }
        }
        names.visit_block(self.within.block);
        let once = |name: &str| names.bound.get(name).is_none_or(|n| *n == 1);
        let value = names.value.filter(|_| once(name))?;
        let mut words = HashSet::new();
        names_in(value.to_token_stream(), &mut words);
        words.iter().all(|w| once(w) && !names.changing.contains(w)).then_some(value)
    }
}

/// How a function has a name.
struct Names<'n, 'a> {
    name: &'n str,
    /// How often each name is given.
    bound: HashMap<String, usize>,
    value: Option<&'a Expr>,
    changing: HashSet<String>,
}

impl<'a> Visit<'a> for Names<'_, 'a> {
    fn visit_local(&mut self, l: &'a syn::Local) {
        if let (Pat::Ident(p), Some(init)) = (&l.pat, &l.init)
            && p.ident == self.name
            && p.mutability.is_none()
            && init.diverge.is_none()
        {
            self.value = Some(&init.expr);
        }
        visit::visit_local(self, l);
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        *self.bound.entry(p.ident.to_string()).or_default() += 1;
        if p.mutability.is_some() {
            self.changing.insert(p.ident.to_string());
        }
        visit::visit_pat_ident(self, p);
    }
}

struct Call<'a> {
    to: usize,
    within: usize,
    /// What it is called on, if it is a method.
    on: Option<&'a Expr>,
    args: Vec<&'a Expr>,
    whole: At,
}

/// The calls of the program's functions.
struct Calls<'p, 'a> {
    functions: &'p [Function<'a>],
    by_name: &'p HashMap<String, Vec<usize>>,
    types: &'p Types,
    /// The function that we are in.
    within: Option<usize>,
    locals: Option<Locals<'a>>,
    found: Vec<Call<'a>>,
    /// The functions that something else than a call names, or a call that could be for several.
    named: HashSet<usize>,
    written: HashSet<String>,
}

impl<'a> Calls<'_, 'a> {
    /// The functions of the program that a name can be for, given what it is called on or belongs to.
    fn meant(&self, name: &str, of: Option<&str>) -> Vec<usize> {
        let all = self.by_name.get(name).map_or(&[][..], |all| &all[..]);
        let exactly = |of: &str| all.iter().copied().filter(|i| self.functions[*i].of == of).collect();
        match of {
            Some(of) if all.iter().any(|i| self.functions[*i].of == of) => exactly(of),
            _ => all.to_vec(),
        }
    }

    fn call(&mut self, to: &[usize], on: Option<&'a Expr>, args: Vec<&'a Expr>, whole: At) {
        match (to, self.within) {
            (&[to], Some(within)) => self.found.push(Call { to, within, on, args, whole }),
            (all, _) => self.named.extend(all),
        }
    }

    /// What the last of the fields of the place is called, which something changes.
    fn changes(&mut self, e: &Expr) {
        match e {
            Expr::Field(f) => {
                self.written.insert(f.member.to_token_stream().to_string());
            }
            Expr::Paren(p) => self.changes(&p.expr),
            Expr::Index(i) => self.changes(&i.expr),
            Expr::Unary(u) if matches!(&*u.expr, Expr::Path(p) if p.path.is_ident("self")) => {
                self.written.insert("self".to_string());
            }
            _ => {}
        }
    }
}

impl<'a> Visit<'a> for Calls<'_, 'a> {
    // Those come one by one, each with its locals.
    fn visit_impl_item_fn(&mut self, _: &'a syn::ImplItemFn) {}

    fn visit_item_fn(&mut self, _: &'a syn::ItemFn) {}

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        let name = m.method.to_string();
        let of = self.locals.as_ref().and_then(|l| type_name(&self.types.of(&m.receiver, l)?));
        let all = self.meant(&name, of.as_deref());
        let changing = |i: &usize| self.functions[*i].sig.receiver().is_some_and(|r| r.mutability.is_some());
        if CHANGES.contains(&&*name) || all.iter().any(changing) {
            self.changes(&m.receiver);
        }
        self.call(&all, Some(&m.receiver), m.args.iter().collect(), inside(&m.paren_token.span));
        visit::visit_expr_method_call(self, m);
    }

    fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
        let Expr::Path(p) = &*c.func else { return visit::visit_expr_call(self, c) };
        let all = self.by_path(p);
        // `World::hit(world, 3)` is not said like the others.
        let method = all.iter().any(|i| self.functions[*i].sig.receiver().is_some());
        if method {
            self.named.extend(all);
        } else {
            self.call(&all, None, c.args.iter().collect(), inside(&c.paren_token.span));
        }
        c.args.iter().for_each(|a| self.visit_expr(a));
    }

    fn visit_expr_path(&mut self, p: &'a syn::ExprPath) {
        let all = self.by_path(p);
        self.named.extend(all);
    }

    fn visit_expr_reference(&mut self, r: &'a syn::ExprReference) {
        if r.mutability.is_some() {
            self.changes(&r.expr);
        }
        visit::visit_expr_reference(self, r);
    }

    fn visit_expr_assign(&mut self, a: &'a syn::ExprAssign) {
        self.changes(&a.left);
        visit::visit_expr_assign(self, a);
    }

    fn visit_expr_binary(&mut self, b: &'a syn::ExprBinary) {
        if super::syntax::is_assignment(&b.op) {
            self.changes(&b.left);
        }
        visit::visit_expr_binary(self, b);
    }

    // What is taken apart can be changed by the names of its parts.
    fn visit_field_pat(&mut self, f: &'a syn::FieldPat) {
        self.written.insert(f.member.to_token_stream().to_string());
        visit::visit_field_pat(self, f);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        if let Some(args) = arguments(m) {
            args.into_iter().for_each(|a| self.visit_expr(a));
            return;
        }
        let mut words = HashSet::new();
        names_in(m.tokens.clone(), &mut words);
        let all = words.iter().filter_map(|w| self.by_name.get(w)).flatten().copied();
        self.named.extend(all.collect::<Vec<_>>());
    }
}

impl Calls<'_, '_> {
    /// The functions that a path is for: `hit` is no method, and `Unit::hit` is one of `Unit`.
    fn by_path(&self, p: &syn::ExprPath) -> Vec<usize> {
        let Some(last) = p.path.segments.last() else { return Vec::new() };
        let of = match p.path.segments.iter().rev().nth(1).map(|s| s.ident.to_string()) {
            None => String::new(),
            Some(of) if of == "Self" => self.within.map(|i| self.functions[i].of.clone()).unwrap_or_default(),
            Some(of) => of,
        };
        let all = self.by_name.get(&last.ident.to_string()).into_iter().flatten().copied();
        all.filter(|i| self.functions[*i].of == of).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPES: &str = "struct Grid { width: i32, height: i32 }\nstruct Unit { at: i32, level: i32 }\n\
                         struct World { grid: Grid, units: Vec<Unit>, tick: i32 }\n";

    fn check(text: &str, wanted: Option<&[&str]>) {
        let new = itself(&format!("{TYPES}{text}"), &HashSet::new()).map(|(new, _)| new);
        let Some(wanted) = wanted else { return assert_eq!(new, None) };
        let new = new.expect("they read it themselves");
        wanted.iter().for_each(|w| assert!(new.contains(w), "{w} in {new}"));
    }

    #[test]
    fn a_function_reads_itself_what_all_callers_read_for_it() {
        check(
            "impl World {\nfn moved(&self, width: i32, height: i32, x: i32) -> i32 {\n(x + 1) % width + height * width\n}\n\
             fn a(&self) -> i32 {\nself.moved(self.grid.width, self.grid.height, 3)\n}\n\
             fn b(&mut self) {\nlet width = self.grid.width;\nself.tick = self.moved(width, self.grid.height, width);\n}\n}\n",
            Some(&[
                "fn moved(&self, x: i32) -> i32 {\nlet width = self.grid.width;",
                "(x + 1) % width + self.grid.height * width",
                "self.moved(3)",
                "self.moved(width)",
            ]),
        );
        check(
            "impl World {\nfn hurt(&mut self, unit: usize, level: i32, mut by: i32) {\nself.units[unit].at -= level * by;\n}\n\
             fn a(&mut self, target: usize) {\nself.hurt(target, self.units[target].level, 1);\n}\n}\n",
            Some(&[
                "fn hurt(&mut self, unit: usize, mut by: i32) {\nlet level = self.units[unit].level;",
                "self.hurt(target, 1);",
            ]),
        );
    }

    #[test]
    fn what_can_be_something_else_is_handed_over() {
        let moved = |a: &str| {
            format!(
                "impl World {{\nfn moved(&mut self, tick: i32) {{\nself.grid.width = tick;\n}}\nfn a(&mut self) {{\n{a}\n}}\n}}\n"
            )
        };
        check(&moved("self.moved(self.tick);\nself.moved(3);"), None);
        check(&moved("let tick = self.tick;\nself.tick += 1;\nself.moved(tick);"), None);
        check(&moved("let f = Self::moved;\nself.moved(self.tick);"), None);
        check(
            &moved("self.moved(self.tick);"),
            Some(&["fn moved(&mut self) {\nlet tick = self.tick;", "self.moved();"]),
        );
    }
}
