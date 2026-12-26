//! Names for what stays as it is for a while.
//!
//! `battle.entities[battle.actions[id].owner].view` is the same each time until something gives the
//! action another owner or the entity another view. A function that needs it more than once in between
//! reads it once: `let view = battle.entities[owner].view;`. What a function that is called there
//! changes counts too, and what those that it calls change.

mod elements;
mod lent;

use super::arms::Functions;
use super::certain::copied;
use super::edits::{At, Edits, at};
use super::snake;
use super::syntax::{
    all_functions, arguments, bare, is_assignment, names_in, parsed, renamed, times, type_name,
};
use super::typed::{Locals, Types, element};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Block, Expr, ImplItemFn, Pat, Stmt, Type};

pub use elements::{Takes, elements, parts};
pub use lent::lent;

/// Library methods that change what they are called on.
const CHANGING: [&str; 34] = [
    "push",
    "pop",
    "pop_front",
    "pop_back",
    "insert",
    "remove",
    "swap_remove",
    "clear",
    "retain",
    "retain_mut",
    "sort",
    "sort_by",
    "sort_by_key",
    "sort_unstable",
    "sort_unstable_by",
    "sort_unstable_by_key",
    "truncate",
    "drain",
    "swap",
    "reverse",
    "resize",
    "take",
    "replace",
    "append",
    "split_off",
    "as_mut",
    "get_or_insert_with",
    "get_or_insert",
    "rotate_left",
    "rotate_right",
    "dedup",
    "fill",
    "take_if",
    "extend_from_within",
];

/// How many names a function gets at most.
const MOST: usize = 60;

/// How often something shared is needed before it gets a name.
const OFTEN_SHARED: usize = 3;

/// The program with such names, but in the functions that are `refused`.
pub fn steady(text: &str, refused: &HashSet<String>) -> Option<String> {
    let file = parsed(text)?;
    let known = Known::new(&file);
    if known.ids.is_empty() {
        return None;
    }
    each_function(text, &file, refused, |of, text| known.function(of, text))
}

/// The program with a name for what an object shares with others, such as the data of a unit, where a
/// function needs it again and again: `let data = &world.units[id].data;`, or its own share of it if it
/// is needed for longer than the world can be lent.
pub fn shared(text: &str, lent: bool, refused: &HashSet<String>) -> Option<String> {
    let file = parsed(text)?;
    let names = if lent { Names::Lent } else { Names::Shared };
    let known = Known { names, ..Known::new(&file) };
    each_function(text, &file, refused, |of, text| known.function(of, text))
}

/// What gets a name.
#[derive(Clone, Copy, PartialEq)]
enum Names {
    /// What is as good as a number.
    Copied,
    /// What is in an `Rc`: a loan of that, or another one of it.
    Lent,
    Shared,
    /// What a method shows of an object: `runs[id].hunt()`, and `runs[id].hunt_mut()`.
    Parts,
}

/// The program with other texts for some of the functions, but not for those that are `refused`. Each
/// is given with the type that it is of.
pub fn each_function(
    text: &str,
    file: &syn::File,
    refused: &HashSet<String>,
    new: impl Fn(&str, &str) -> Option<String>,
) -> Option<String> {
    let named = Functions::of(text);
    let functions: Vec<(String, At)> = all_functions(file)
        .map(|(of, _, sig, block)| (of, at(sig).start..at(block).end))
        .filter(|(_, part)| !named.at(part.start).is_some_and(|f| refused.contains(&f)))
        .collect();
    let mut edits = Edits::new(text);
    let mut found = false;
    for (of, part) in functions {
        if let Some(new) = new(&of, &text[part.clone()]) {
            edits.put(part, new);
            found = true;
        }
    }
    found.then(|| edits.rendered(&(0..text.len())))
}

/// Numbers of things that can change.
#[derive(Clone, Default, PartialEq)]
struct Numbers(Vec<u64>);

impl Numbers {
    fn add(&mut self, n: usize) {
        if self.0.len() <= n / 64 {
            self.0.resize(n / 64 + 1, 0);
        }
        self.0[n / 64] |= 1 << (n % 64);
    }

    fn has(&self, n: usize) -> bool {
        self.0.get(n / 64).is_some_and(|w| w >> (n % 64) & 1 == 1)
    }

    /// Adds the others. True if there was one that is new.
    fn join(&mut self, other: &Numbers) -> bool {
        if self.0.len() < other.0.len() {
            self.0.resize(other.0.len(), 0);
        }
        let mut new = false;
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            new |= *b & !*a != 0;
            *a |= b;
        }
        new
    }
}

/// What a place in a function changes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Change {
    /// A field of a struct, or of whichever struct has one with the name.
    Field(Option<String>, String),
    /// An object of the type gives its place to another, or a list of them loses some.
    Whole(String),
    Local(String),
    /// What the function does, which can be one of several.
    Call(Vec<usize>),
    Anything,
}

/// What the program knows of itself.
struct Known {
    names: Names,
    types: Types,
    copied: HashSet<String>,
    /// The structs and enums, and the traits.
    own: HashSet<String>,
    /// The types that say where in a list an object is.
    ids: HashSet<String>,
    /// The methods that only look into the field that says of what kind an object is.
    kinds: HashMap<(String, String), String>,
    /// The methods that only show a part of an object, or something that it has the place of.
    parts: HashSet<(String, String)>,
    functions: HashMap<(String, String), usize>,
    by_name: HashMap<String, Vec<usize>>,
    /// The numbers of the fields that something changes, and of the types whose objects are replaced.
    fields: HashMap<(String, String), usize>,
    wholes: HashMap<String, usize>,
    /// What each function changes, and what all of them do.
    changes: Vec<Numbers>,
    all: Numbers,
}

impl Known {
    fn new(file: &syn::File) -> Known {
        let mut known = Known {
            names: Names::Copied,
            types: Types::new(file),
            copied: copied(file),
            own: HashSet::new(),
            ids: HashSet::new(),
            kinds: HashMap::new(),
            parts: HashSet::new(),
            functions: HashMap::new(),
            by_name: HashMap::new(),
            fields: HashMap::new(),
            wholes: HashMap::new(),
            changes: Vec::new(),
            all: Numbers::default(),
        };
        for i in &file.items {
            match i {
                syn::Item::Struct(syn::ItemStruct { ident, .. })
                | syn::Item::Enum(syn::ItemEnum { ident, .. })
                | syn::Item::Trait(syn::ItemTrait { ident, .. }) => {
                    known.own.insert(ident.to_string());
                }
                // `impl Index<UnitId> for Vec<Unit>`
                syn::Item::Impl(i) => {
                    if let Some((_, path, _)) = &i.trait_
                        && let Some(last) = path.segments.last().filter(|s| s.ident == "Index")
                        && let syn::PathArguments::AngleBracketed(args) = &last.arguments
                        && let Some(syn::GenericArgument::Type(id)) = args.args.first()
                    {
                        known.ids.extend(type_name(id));
                    }
                }
                syn::Item::Type(t) if t.ident.to_string().ends_with("Id") => {
                    known.ids.insert(t.ident.to_string());
                }
                _ => {}
            }
        }
        for (n, (of, _, sig, block)) in all_functions(file).enumerate() {
            let name = sig.ident.to_string();
            known.functions.insert((of.clone(), name.clone()), n);
            known.by_name.entry(name.clone()).or_default().push(n);
            if elements::shows(sig, block) {
                known.parts.insert((of.clone(), name.clone()));
            }
            if sig.inputs.len() == 1
                && let [Stmt::Expr(Expr::Match(m), None)] = &block.stmts[..]
                && let Expr::Reference(r) = &*m.expr
                && r.mutability.is_none()
                && let Expr::Field(f) = &*r.expr
                && let syn::Member::Named(field) = &f.member
            {
                known.kinds.insert((of, name), field.to_string());
            }
        }
        known.follow(file);
        known
    }

    /// Finds out what the functions change.
    fn follow(&mut self, file: &syn::File) {
        let found: Vec<Vec<Change>> = all_functions(file)
            .map(|(of, _, sig, block)| {
                let locals = Locals::new(&of, sig, block);
                changes(self, &locals, block).into_iter().map(|(_, c)| c).collect()
            })
            .collect();
        let mut names: HashMap<String, Vec<usize>> = HashMap::new();
        for c in found.iter().flatten() {
            match c {
                Change::Field(Some(of), name) => {
                    let next = self.fields.len() + self.wholes.len();
                    let n = *self.fields.entry((of.clone(), name.clone())).or_insert(next);
                    names.entry(name.clone()).or_default().push(n);
                }
                Change::Whole(of) => {
                    let next = self.fields.len() + self.wholes.len();
                    self.wholes.entry(of.clone()).or_insert(next);
                }
                _ => {}
            }
        }
        // A field of what is not known is one of each struct that has such a field.
        for c in found.iter().flatten() {
            if let Change::Field(None, name) = c {
                for of in self.types.with(name) {
                    let next = self.fields.len() + self.wholes.len();
                    self.fields.entry((of, name.clone())).or_insert(next);
                }
            }
        }
        self.changes = vec![Numbers::default(); found.len()];
        for (n, changes) in found.iter().enumerate() {
            let own = changes.iter().fold(Numbers::default(), |mut own, c| {
                own.join(&self.numbers(c));
                own
            });
            self.all.join(&own);
            self.changes[n] = own;
        }
        // The calls go around until nothing new comes of them.
        let mut more = true;
        while more {
            more = false;
            for (n, changes) in found.iter().enumerate().rev() {
                for c in changes {
                    let other = match c {
                        Change::Call(of) => {
                            of.iter().filter(|c| **c != n).map(|c| &self.changes[*c]).cloned()
                        }
                        _ => continue,
                    };
                    for other in other.collect::<Vec<_>>() {
                        more |= self.changes[n].join(&other);
                    }
                }
                if changes.contains(&Change::Anything) {
                    let all = self.all.clone();
                    more |= self.changes[n].join(&all);
                }
            }
        }
    }

    fn numbers(&self, change: &Change) -> Numbers {
        let mut out = Numbers::default();
        match change {
            Change::Field(Some(of), name) => {
                let known = self.fields.get(&(of.clone(), name.clone()));
                known.into_iter().for_each(|n| out.add(*n));
            }
            Change::Field(None, name) => {
                let all = self.fields.iter().filter(|((_, field), _)| field == name);
                all.for_each(|(_, n)| out.add(*n));
            }
            Change::Whole(of) => self.wholes.get(of).into_iter().for_each(|n| out.add(*n)),
            Change::Local(_) => {}
            Change::Call(of) => of.iter().for_each(|n| _ = out.join(&self.changes[*n])),
            Change::Anything => _ = out.join(&self.all),
        }
        out
    }

    /// Whether what has the type is as good as a number.
    fn is_small(&self, ty: &Type) -> bool {
        let name = type_name(ty).unwrap_or_default();
        self.copied.contains(&name) || name == "Option" && element(ty).is_some_and(|t| self.is_small(&t))
    }

    /// The function with a name for each such value that it needs more than once.
    fn function(&self, of: &str, text: &str) -> Option<String> {
        let mut now = text.to_string();
        for _ in 0..MOST {
            let Some(new) = self.named(of, &now) else { break };
            now = new;
        }
        (now != text).then(|| without_idle(&now).unwrap_or(now))
    }

    fn often(&self) -> usize {
        if self.names == Names::Copied { 2 } else { OFTEN_SHARED }
    }

    fn named(&self, of: &str, text: &str) -> Option<String> {
        let f: ImplItemFn = syn::parse_str(text).ok()?;
        let locals = Locals::new(of, &f.sig, &f.block);
        let look = Look::of(self, &locals, &f);
        let mut by_key: HashMap<&str, Vec<&Use>> = HashMap::new();
        for u in &look.uses {
            by_key.entry(&u.path.key).or_default().push(u);
        }
        let mut often: Vec<(&str, Vec<&Use>)> =
            by_key.into_iter().filter(|(_, uses)| uses.len() >= self.often()).collect();
        if often.is_empty() {
            return None;
        }
        often.sort_by_key(|(key, uses)| (key.len(), uses[0].at.start));
        let room = Room::new(self, &locals, text, &f, &look);
        let runs: Vec<Run> = often.iter().filter_map(|(_, uses)| room.run(uses)).collect();
        runs.iter().find_map(|run| {
            // What is only a part of something else that is needed as often needs no name.
            let part = |other: &Run| {
                run.uses.iter().all(|u| other.uses.iter().any(|o| o.at != u.at && inside(&u.at, &o.at)))
            };
            if runs.iter().any(part) { None } else { room.put(run) }
        })
    }
}

fn inside(a: &At, b: &At) -> bool {
    b.start <= a.start && a.end <= b.end
}

/// Uses of a value between which it stays as it is.
struct Run<'a> {
    /// Before this it is worked out.
    before: &'a Part<'a>,
    space: &'a At,
    path: &'a Path,
    uses: Vec<&'a Use>,
}

/// A function that a name is put into.
struct Room<'a> {
    known: &'a Known,
    text: &'a str,
    f: &'a ImplItemFn,
    look: &'a Look<'a>,
    names: HashSet<String>,
    changes: Vec<(usize, Numbers, Change)>,
    /// The arms of each `match` and the blocks of each `if`, of which only one is ever gone through.
    ways: Vec<Vec<At>>,
    /// In which of them the uses and the changes are, each as the number of the `match` and of its arm.
    arms: HashMap<usize, Vec<(usize, usize)>>,
}

impl<'a> Room<'a> {
    fn new(
        known: &'a Known,
        locals: &Locals,
        text: &'a str,
        f: &'a ImplItemFn,
        look: &'a Look<'a>,
    ) -> Room<'a> {
        let mut names = HashSet::new();
        names_in(f.to_token_stream(), &mut names);
        let changes = changes(known, locals, &f.block);
        let changes = changes.into_iter().map(|(place, c)| (place, known.numbers(&c), c)).collect();
        let changes: Vec<(usize, Numbers, Change)> = changes;
        let mut ways = Ways(Vec::new());
        ways.visit_block(&f.block);
        let ways = ways.0;
        let places = changes.iter().map(|c| c.0).chain(look.uses.iter().map(|u| u.at.start));
        let arms_of = |place: usize| -> Vec<(usize, usize)> {
            // What a call does is done at its end.
            let arm = |all: &Vec<At>| all.iter().position(|w| w.start <= place && place <= w.end);
            ways.iter().enumerate().filter_map(|(n, all)| Some((n, arm(all)?))).collect()
        };
        let arms = places.map(|place| (place, arms_of(place))).collect();
        Room { known, text, f, look, names, changes, ways, arms }
    }

    /// Where the value can become another one.
    fn changed(&self, path: &Path) -> Vec<usize> {
        let changed = |numbers: &Numbers, c: &Change| {
            path.on.iter().any(|n| numbers.has(*n))
                || matches!(c, Change::Local(name) if path.locals.contains(name))
        };
        let mut places: Vec<usize> =
            self.changes.iter().filter(|(_, n, c)| changed(n, c)).map(|(place, ..)| *place).collect();
        places.sort_unstable();
        places.dedup();
        places
    }

    /// Whether the two are in different arms of one `match`.
    fn apart(&self, a: usize, b: usize) -> bool {
        let (a, b) = (&self.arms[&a], &self.arms[&b]);
        a.iter().any(|(way, arm)| b.iter().any(|(other, there)| way == other && arm != there))
    }

    /// Up to where the value stays as it is from a place on.
    fn until(&self, from: usize, path: &Path) -> usize {
        self.changed(path).into_iter().find(|place| *place >= from).unwrap_or(usize::MAX)
    }

    /// Whether these are in so many arms of one `match` that a name for all of them says something.
    fn in_most(&self, uses: &[&Use]) -> bool {
        self.ways.iter().any(|all| {
            let of = all.iter().filter(|w| uses.iter().any(|u| inside(&u.at, w))).count();
            of > 2 && of * 3 >= all.len()
        })
    }

    /// The most uses of a value that one name can do for.
    fn run<'r>(&'r self, uses: &[&'r Use]) -> Option<Run<'r>> {
        let mut best: Option<Run> = None;
        let changed = self.changed(&uses[0].path);
        for space in &self.look.spaces {
            for s in &space.parts {
                let first = uses.iter().find(|u| {
                    inside(&u.at, &s.at)
                        && u.path.roots.iter().all(|r| *r <= s.at.start)
                        && (!u.path.perhaps || s.always(&u.at))
                });
                let Some(first) = first else { continue };
                let after = &changed[changed.partition_point(|place| *place < s.at.start)..];
                let until = after.first().copied().unwrap_or(usize::MAX);
                let within =
                    uses.iter().copied().filter(|u| inside(&u.at, &space.at) && s.at.start <= u.at.start);
                let within: Vec<&Use> = within.collect();
                // What happens in one arm does not matter to another one.
                let stays = |u: &&&Use| {
                    let before = after.iter().take_while(|place| **place <= u.at.start);
                    { before }.all(|place| self.apart(*place, u.at.start))
                };
                let mut here: Vec<&Use> = within.iter().filter(stays).copied().collect();
                if !self.in_most(&here) {
                    here.retain(|u| u.at.start < until);
                }
                // Of the places that do for as many, the one that is the furthest in, and the last.
                if here.len() >= self.known.often()
                    && best.as_ref().is_none_or(|b| {
                        here.len() > b.uses.len() || here.len() == b.uses.len() && inside(&s.at, &b.before.at)
                    })
                {
                    best = Some(Run { before: s, space: &space.at, path: &first.path, uses: here });
                }
            }
        }
        best
    }

    fn put(&self, run: &Run) -> Option<String> {
        let Run { before: s, space, path: first, uses: here } = run;
        let from = s.at.start;
        let mut edits = Edits::new(self.text);
        // One that has a name already.
        let known =
            s.itself().filter(|(name, e)| here.iter().any(|u| u.at == *e) && self.bindings(name).0 == 1);
        let itself = |u: &Use| {
            let parts = self.look.spaces.iter().flat_map(|b| &b.parts);
            { parts }.find_map(|s| s.itself().filter(|(_, e)| *e == u.at).map(|(other, _)| (s, other)))
        };
        // A name is free, too, that is only there for this value so far.
        let free = |n: &String| {
            let own = || here.iter().filter(|u| itself(u).is_some_and(|(_, other)| other == *n)).count();
            !self.names.contains(n) || self.bindings(n).0 == own() && own() > 0
        };
        let name = match &known {
            Some((name, _)) => name.clone(),
            None => first.names().into_iter().find(|n| free(n) && !is_word(n))?,
        };
        for u in here {
            if known.as_ref().is_some_and(|(_, e)| u.at == *e) {
                continue;
            }
            let own = itself(u);
            match own {
                Some((s, other)) if other == name && known.is_none() => edits.without(s.at.clone()),
                Some((s, other)) if self.bindings(&other) == (1, 0) => {
                    edits.without(s.at.clone());
                    renamed(self.f.block.to_token_stream(), &other, &name, &mut edits);
                }
                _ => match &u.field {
                    Some((part, field)) if *field == name => edits.instead(part.clone(), name.clone()),
                    _ if u.lent && self.known.names == Names::Shared => {
                        edits.instead(u.at.clone(), format!("&{name}"));
                    }
                    _ => edits.instead(u.at.clone(), name.clone()),
                },
            }
        }
        // At last, as what is put in the place of something takes that of all that is there.
        if known.is_none() {
            let bare = matches!(s.node, Node::Expr(_));
            let (lent, own) = match self.known.names {
                Names::Copied => ("", ""),
                Names::Lent => ("&", ""),
                Names::Shared => ("", ".clone()"),
                Names::Parts => unreachable!("parts are lent as elements are"),
            };
            let open = if bare { "{ " } else { "" };
            edits.put(from..from, format!("{open}let {name} = {lent}{}{own};\n", first.code));
            if bare {
                edits.put(space.end..space.end, " }");
            }
        }
        Some(edits.rendered(&(0..self.text.len())))
    }

    /// How often something gets the name in the function, and how often a field has it for its value
    /// without saying so.
    fn bindings(&self, name: &str) -> (usize, usize) {
        struct Times<'n>(&'n str, (usize, usize));
        impl<'e> Visit<'e> for Times<'_> {
            fn visit_pat_ident(&mut self, p: &'e syn::PatIdent) {
                self.1.0 += usize::from(p.ident == self.0);
            }
            fn visit_field_value(&mut self, v: &'e syn::FieldValue) {
                let short =
                    v.colon_token.is_none() && matches!(&v.member, syn::Member::Named(n) if n == self.0);
                self.1.1 += usize::from(short);
                visit::visit_field_value(self, v);
            }
            fn visit_macro(&mut self, m: &'e syn::Macro) {
                arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
            }
        }
        let mut times = Times(name, (0, 0));
        times.visit_impl_item_fn(self.f);
        times.1
    }
}

/// Finds what of a function only one part of is ever gone through.
struct Ways(Vec<Vec<At>>);

impl<'a> Visit<'a> for Ways {
    fn visit_expr_match(&mut self, m: &'a syn::ExprMatch) {
        self.0.push(m.arms.iter().map(|a| at(&*a.body)).collect());
        visit::visit_expr_match(self, m);
    }

    fn visit_expr_if(&mut self, i: &'a syn::ExprIf) {
        if let Some((_, other)) = &i.else_branch {
            self.0.push(vec![at(&i.then_branch), at(&**other)]);
        }
        visit::visit_expr_if(self, i);
    }
}

fn is_word(name: &str) -> bool {
    syn::parse_str::<syn::Ident>(name).is_err()
}

/// Without the loans that nothing reads any more.
fn without_idle(text: &str) -> Option<String> {
    let f: ImplItemFn = syn::parse_str(text).ok()?;
    struct Idle(Vec<At>);
    impl<'a> Visit<'a> for Idle {
        fn visit_block(&mut self, b: &'a Block) {
            for (i, s) in b.stmts.iter().enumerate() {
                if let Stmt::Local(syn::Local { pat: Pat::Ident(p), init: Some(init), .. }) = s
                    && matches!(&*init.expr, Expr::Reference(_))
                {
                    let read = b.stmts[i + 1..].iter().find(|s| times(s.to_token_stream(), &p.ident) > 0);
                    // Something else gets the name.
                    let other = |s: &Stmt| match s {
                        Stmt::Local(syn::Local { pat: Pat::Ident(o), init: Some(init), .. }) => {
                            o.ident == p.ident && times(init.expr.to_token_stream(), &p.ident) == 0
                        }
                        _ => false,
                    };
                    if read.is_none_or(other) {
                        self.0.push(at(s));
                    }
                }
            }
            visit::visit_block(self, b);
        }
    }
    let mut idle = Idle(Vec::new());
    idle.visit_block(&f.block);
    let mut edits = Edits::new(text);
    let found = !idle.0.is_empty();
    idle.0.into_iter().for_each(|part| edits.without(part));
    found.then(|| edits.rendered(&(0..text.len())))
}

/// Statements one after another; or an expression, where a block would do as well.
struct Space<'a> {
    at: At,
    parts: Vec<Part<'a>>,
}

struct Part<'a> {
    at: At,
    node: Node<'a>,
}

enum Node<'a> {
    Stmt(&'a Stmt),
    Expr(&'a Expr),
}

impl Part<'_> {
    /// `let owner = battle.actions[id].owner;`: the name, and where what it stands for is.
    fn itself(&self) -> Option<(String, At)> {
        let Node::Stmt(Stmt::Local(l)) = self.node else { return None };
        let (Pat::Ident(p), Some(init)) = (&l.pat, &l.init) else { return None };
        // Another one of what is shared.
        let of = shared_of(&init.expr).unwrap_or(&init.expr);
        (p.mutability.is_none() && p.by_ref.is_none() && init.diverge.is_none())
            .then(|| (p.ident.to_string(), at(of)))
    }

    /// Whether it always works out what is at the place.
    fn always(&self, part: &At) -> bool {
        match &self.node {
            Node::Stmt(s) => always(s, part),
            Node::Expr(e) => certainly(e, part),
        }
    }
}

/// `unit.data` of `unit.data.clone()`.
fn shared_of(e: &Expr) -> Option<&Expr> {
    match e {
        Expr::MethodCall(m) if m.method == "clone" && matches!(*m.receiver, Expr::Field(_)) => {
            Some(&m.receiver)
        }
        _ => None,
    }
}

fn always(s: &Stmt, part: &At) -> bool {
    match s {
        Stmt::Local(l) => l.init.as_ref().is_some_and(|i| certainly(&i.expr, part)),
        Stmt::Expr(e, _) => certainly(e, part),
        Stmt::Macro(m) => arguments(&m.mac).into_iter().flatten().any(|e| certainly(e, part)),
        Stmt::Item(_) => false,
    }
}

fn certainly(e: &Expr, part: &At) -> bool {
    let whole = at(e);
    if !inside(part, &whole) {
        return false;
    }
    let one = |e: &Expr| certainly(e, part);
    match e {
        Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) => one(&b.left),
        Expr::If(i) => one(&i.cond),
        Expr::Match(m) => one(&m.expr),
        Expr::While(w) => one(&w.cond),
        Expr::ForLoop(l) => one(&l.expr),
        Expr::Closure(_) | Expr::Loop(_) => false,
        Expr::Block(b) => b.block.stmts.first().is_some_and(|s| always(s, part)),
        Expr::Macro(m) => arguments(&m.mac).into_iter().flatten().any(one),
        _ => {
            struct Parts<'a>(&'a At, bool);
            impl<'e> Visit<'e> for Parts<'_> {
                fn visit_expr(&mut self, e: &'e Expr) {
                    self.1 |= certainly(e, self.0);
                }
            }
            let mut parts = Parts(part, whole == *part);
            visit::visit_expr(&mut parts, e);
            parts.1
        }
    }
}

/// What the block of a function changes, each with where.
fn changes(known: &Known, locals: &Locals, block: &Block) -> Vec<(usize, Change)> {
    struct Names(HashMap<String, String>);
    impl<'a> Visit<'a> for Names {
        fn visit_field_pat(&mut self, f: &'a syn::FieldPat) {
            if let (syn::Member::Named(field), Pat::Ident(p)) = (&f.member, &*f.pat) {
                self.0.insert(p.ident.to_string(), field.to_string());
            }
            visit::visit_field_pat(self, f);
        }
    }
    let mut parts = Names(HashMap::new());
    parts.visit_block(block);
    let mut look = Changes { known, locals, parts: parts.0, found: Vec::new() };
    look.visit_block(block);
    look.found
}

struct Changes<'a> {
    known: &'a Known,
    locals: &'a Locals<'a>,
    /// The names that patterns give to fields.
    parts: HashMap<String, String>,
    found: Vec<(usize, Change)>,
}

impl Changes<'_> {
    fn of(&self, e: &Expr) -> Option<Type> {
        self.known.types.of(e, self.locals)
    }

    fn add(&mut self, place: usize, change: Change) {
        self.found.push((place, change));
    }

    /// One object takes the place of another, or a list of them does.
    fn whole(&mut self, e: &Expr, place: usize) {
        let ty = self.of(e);
        let ty = if ty.as_ref().is_some_and(is_list) { ty.as_ref().and_then(element) } else { ty };
        let change = ty.as_ref().and_then(type_name).map_or(Change::Anything, Change::Whole);
        self.add(place, change);
    }

    /// Something else is at the place from now on.
    fn change(&mut self, e: &Expr, place: usize) {
        match bare(e) {
            Expr::Field(f) => {
                if let syn::Member::Named(field) = &f.member {
                    let of = self.of(&f.base).as_ref().and_then(type_name);
                    self.add(place, Change::Field(of, field.to_string()));
                }
            }
            Expr::Path(p) => {
                self.found.extend(p.path.get_ident().map(|n| (place, Change::Local(n.to_string()))));
            }
            Expr::Unary(u) => {
                self.through(&u.expr, place);
                self.whole(&u.expr, place);
            }
            e => self.whole(e, place),
        }
    }

    /// Something else is behind the reference, or in the place itself.
    fn through(&mut self, e: &Expr, place: usize) {
        self.change(e, place);
        if let Expr::Path(p) = bare(e)
            && let Some(field) = p.path.get_ident().and_then(|n| self.parts.get(&n.to_string()))
        {
            let field = field.clone();
            self.add(place, Change::Field(None, field));
        }
    }

    /// What a function of the program does, or one of several with its name.
    fn called(&mut self, of: Option<&str>, name: &str, place: usize) -> bool {
        let known = self.known;
        let all = match of.and_then(|of| known.functions.get(&(of.to_string(), name.to_string()))) {
            Some(one) => vec![*one],
            None if of.is_some_and(|of| of.len() > 1 && !known.own.contains(of)) => return false,
            None => match known.by_name.get(name) {
                Some(all) => all.clone(),
                None => return false,
            },
        };
        self.add(place, Change::Call(all));
        true
    }

    /// What is lent to a function of the library can become something else.
    fn lent<'e>(&mut self, args: impl Iterator<Item = &'e Expr>, place: usize) {
        for a in args {
            if let Expr::Reference(r) = a
                && r.mutability.is_some()
            {
                self.change(&r.expr, place);
                self.whole(&r.expr, place);
            }
        }
    }

    /// What is changed within can be so from the start, if that is more than once.
    fn again(&mut self, start: usize, look: impl FnOnce(&mut Self)) {
        let known = self.found.len();
        look(self);
        let more: Vec<_> = self.found[known..].iter().map(|(_, c)| (start, c.clone())).collect();
        self.found.extend(more);
    }
}

impl<'a> Visit<'a> for Changes<'_> {
    fn visit_expr_assign(&mut self, a: &'a syn::ExprAssign) {
        self.again(at(a).start, |l| l.visit_expr(&a.right));
        self.visit_expr(&a.left);
        self.change(&a.left, at(a).end);
    }

    fn visit_expr_binary(&mut self, b: &'a syn::ExprBinary) {
        if is_assignment(&b.op) {
            self.again(at(b).start, |l| l.visit_expr(&b.right));
            self.visit_expr(&b.left);
            self.change(&b.left, at(b).end);
        } else {
            visit::visit_expr_binary(self, b);
        }
    }

    fn visit_expr_reference(&mut self, r: &'a syn::ExprReference) {
        visit::visit_expr_reference(self, r);
        if r.mutability.is_some() {
            // What changes an object names its fields, or says what takes its place.
            let ty = self.of(&r.expr);
            let own = |t: &Type| is_list(t) || type_name(t).is_some_and(|n| self.known.own.contains(&n));
            if !ty.as_ref().is_some_and(own) {
                self.through(&r.expr, at(r).end);
            }
        }
    }

    fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
        visit::visit_expr_call(self, c);
        let end = at(c).end;
        let Expr::Path(p) = &*c.func else {
            // A closure in a field says what it takes.
            let ty = self.of(&c.func).map(|t| t.to_token_stream().to_string());
            if ty.is_none_or(|t| t.contains("mut ") || t.contains("Mut")) {
                self.add(end, Change::Anything);
            }
            return;
        };
        let mut names = p.path.segments.iter().rev().map(|s| s.ident.to_string());
        let (name, of) = (names.next().unwrap_or_default(), names.next());
        if of.as_deref() == Some("mem") {
            for a in &c.args {
                let e = if let Expr::Reference(r) = a { &*r.expr } else { a };
                self.through(e, end);
                self.whole(e, end);
            }
            return;
        }
        let made = name.starts_with(char::is_uppercase);
        let known = match &of {
            Some(of) if of == "Self" => self.called(Some(self.locals.of()), &name, end),
            Some(of) => self.called(Some(of), &name, end),
            None => made || self.called(Some(""), &name, end),
        };
        if !known && of.is_none() {
            self.add(end, Change::Anything);
        } else if !known {
            self.lent(c.args.iter(), end);
        }
    }

    fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
        visit::visit_expr_method_call(self, m);
        let end = at(m).end;
        let method = m.method.to_string();
        let ty = self.of(&m.receiver);
        let of = ty.as_ref().and_then(type_name);
        if self.called(of.as_deref(), &method, end) {
            return;
        }
        self.lent(m.args.iter(), end);
        if CHANGING.contains(&&*method) {
            if ty.as_ref().is_some_and(is_list) {
                if method != "push" {
                    self.whole(&m.receiver, end);
                }
            } else {
                self.through(&m.receiver, end);
            }
        }
    }

    fn visit_expr_for_loop(&mut self, f: &'a syn::ExprForLoop) {
        self.visit_expr(&f.expr);
        self.again(at(f).start, |l| l.visit_block(&f.body));
    }

    fn visit_expr_while(&mut self, w: &'a syn::ExprWhile) {
        self.again(at(w).start, |l| visit::visit_expr_while(l, w));
    }

    fn visit_expr_loop(&mut self, w: &'a syn::ExprLoop) {
        self.again(at(w).start, |l| visit::visit_expr_loop(l, w));
    }

    fn visit_expr_closure(&mut self, c: &'a syn::ExprClosure) {
        self.again(at(c).start, |l| visit::visit_expr_closure(l, c));
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

fn is_list(ty: &Type) -> bool {
    matches!(ty, Type::Array(_) | Type::Slice(_))
        || type_name(ty).is_some_and(|n| n == "Vec" || n == "VecDeque")
}

struct Bound {
    name: String,
    place: usize,
    changes: bool,
    /// What it is a loan of.
    stands_for: Option<Path>,
}

#[derive(Clone)]
struct Path {
    code: String,
    /// The same with what its names stand for, and with where the others are given.
    key: String,
    /// The struct that the last field on the way is one of.
    of: String,
    /// Where its names are given.
    roots: Vec<usize>,
    /// The numbers of what it is another value after.
    on: Vec<usize>,
    /// Its names that can stand for something else later.
    locals: Vec<String>,
    /// Whether something is found in a list on the way.
    deep: bool,
    /// Whether it may not be there.
    perhaps: bool,
}

impl Path {
    fn then(mut self, more: &str) -> Path {
        self.code.push_str(more);
        self.key.push_str(more);
        self
    }

    /// What it can be called: `view`, or `target_view`.
    fn names(&self) -> Vec<String> {
        let code = self.code.trim_end_matches(".unwrap()");
        let last = code.rsplit('.').next().unwrap_or_default().to_string();
        let index = self.key.trim_end_matches(".unwrap()").rsplit_once("].").map_or("", |(list, _)| list);
        let on = index.rsplit(['[', '.']).map(|w| w.trim_end_matches(']')).find(|w| *w != "unwrap()");
        let of = on.map(|w| w.split('#').next().unwrap_or(w));
        let of = of.filter(|w| !matches!(*w, "self" | "id") && !is_word(w)).map(str::to_string);
        let long = of.into_iter().chain([snake(&self.of)]).map(|of| format!("{of}_{last}"));
        std::iter::once(last.clone()).chain(long).collect()
    }
}

struct Use {
    path: Path,
    at: At,
    /// The field of a struct that it is the value of, with its name.
    field: Option<(At, String)>,
    /// Whether it is `&` with what has the value.
    lent: bool,
}

/// Finds the uses of such values in a function.
struct Look<'a> {
    known: &'a Known,
    locals: &'a Locals<'a>,
    scope: Vec<Bound>,
    uses: Vec<Use>,
    /// The elements of lists, with where they are.
    elements: Vec<(At, Path)>,
    spaces: Vec<Space<'a>>,
}

impl<'a> Look<'a> {
    fn of(known: &'a Known, locals: &'a Locals<'a>, f: &'a ImplItemFn) -> Look<'a> {
        let (scope, uses, elements, spaces) = Default::default();
        let mut look = Look { known, locals, scope, uses, elements, spaces };
        for input in &f.sig.inputs {
            match input {
                syn::FnArg::Receiver(r) => look.scope.push(Bound {
                    name: "self".into(),
                    place: 0,
                    changes: r.reference.is_none() && r.mutability.is_some(),
                    stands_for: None,
                }),
                syn::FnArg::Typed(t) => look.bind(&t.pat, 0),
            }
        }
        look.visit_block(&f.block);
        look
    }

    /// The names in the pattern stand for something from the place on.
    fn bind(&mut self, pat: &Pat, place: usize) {
        struct Names(Vec<(String, bool)>);
        impl<'e> Visit<'e> for Names {
            fn visit_pat_ident(&mut self, p: &'e syn::PatIdent) {
                self.0.push((p.ident.to_string(), p.mutability.is_some()));
                visit::visit_pat_ident(self, p);
            }
        }
        let mut names = Names(Vec::new());
        names.visit_pat(pat);
        for (name, changes) in names.0 {
            self.scope.push(Bound { name, place, changes, stands_for: None });
        }
    }

    fn path(&self, e: &Expr) -> Option<Path> {
        let known = self.known;
        match e {
            Expr::Paren(p) => self.path(&p.expr),
            Expr::Path(p) => {
                let name = p.path.get_ident()?.to_string();
                let bound = self.scope.iter().rfind(|b| b.name == name)?;
                let own = Path {
                    key: format!("{name}#{}", bound.place),
                    locals: if bound.changes { vec![name.clone()] } else { Vec::new() },
                    code: name,
                    of: String::new(),
                    roots: vec![bound.place],
                    on: Vec::new(),
                    deep: false,
                    perhaps: false,
                };
                // It is there where the loan is, so it is there now. A name in it that can stand for
                // something else later would not say the same any more: `let step = &steps[at];`.
                Some(match &bound.stands_for {
                    Some(of) if of.locals.is_empty() => {
                        Path { key: of.key.clone(), on: of.on.clone(), deep: of.deep, ..own }
                    }
                    _ => own,
                })
            }
            Expr::Field(f) => {
                let syn::Member::Named(name) = &f.member else { return None };
                let name = name.to_string();
                let of = type_name(&known.types.of(&f.base, self.locals)?)?;
                let mut path = self.path(&f.base)?.then(&format!(".{name}"));
                path.on.extend(known.wholes.get(&of));
                path.on.extend(known.fields.get(&(of.clone(), name)));
                Some(Path { of, ..path })
            }
            Expr::Index(i) => {
                let of = type_name(&known.types.of(e, self.locals)?)?;
                let id = type_name(&known.types.of(&i.index, self.locals)?)?;
                if !known.ids.contains(&id) {
                    return None;
                }
                let (mut list, index) = (self.path(&i.expr)?, self.path(&i.index)?);
                list.on.extend(index.on.iter().chain(known.wholes.get(&of)));
                list.roots.extend(&index.roots);
                list.locals.extend(index.locals);
                Some(Path {
                    code: format!("{}[{}]", list.code, index.code),
                    key: format!("{}[{}]", list.key, index.key),
                    deep: true,
                    perhaps: list.perhaps || index.perhaps,
                    ..list
                })
            }
            Expr::MethodCall(m) if known.names == Names::Parts && m.method != "unwrap" => self.part(m),
            Expr::MethodCall(m) if m.args.is_empty() => {
                let mut path = self.path(&m.receiver)?;
                if m.method == "unwrap" {
                    if !matches!(&*m.receiver, Expr::Field(_) | Expr::Path(_)) {
                        return None;
                    }
                } else {
                    let of = type_name(&known.types.of(&m.receiver, self.locals)?)?;
                    let field = known.kinds.get(&(of.clone(), m.method.to_string()))?;
                    path.on.extend(known.wholes.get(&of));
                    path.on.extend(known.fields.get(&(of, field.clone())));
                }
                path.on.extend(known.wholes.get(&type_name(&known.types.of(e, self.locals)?)?));
                Some(Path { perhaps: true, ..path.then(&format!(".{}()", m.method)) })
            }
            _ => None,
        }
    }

    /// `runs[id].hunt()`, also for `runs[id].hunt_mut()`, and `world.view(unit)`.
    fn part(&self, m: &syn::ExprMethodCall) -> Option<Path> {
        let known = self.known;
        let of = type_name(&known.types.of(&m.receiver, self.locals)?)?;
        let is = |name: &str| known.parts.contains(&(of.clone(), name.to_string()));
        let name = m.method.to_string();
        let base = name.strip_suffix("_mut").filter(|base| is(base)).unwrap_or(&name);
        if !is(&name) {
            return None;
        }
        let on = self.path(&m.receiver)?;
        let Some(id) = m.args.first() else { return Some(on.then(&format!(".{base}()"))) };
        let id = self.path(id)?;
        let mut path = Path { key: format!("{}.{base}({})", on.key, id.key), ..on };
        path.code = format!("{}.{base}({})", path.code, id.code);
        path.on.extend(&id.on);
        path.roots.extend(&id.roots);
        path.locals.extend(id.locals);
        Some(path)
    }

    fn found(&mut self, e: &Expr, field: Option<(At, String)>) {
        self.element(e);
        if self.known.names == Names::Parts {
            return;
        }
        if self.known.names != Names::Copied {
            return self.found_shared(e);
        }
        let way = match e {
            Expr::Field(_) => true,
            Expr::MethodCall(m) => m.method == "unwrap",
            _ => false,
        };
        if way
            && let Some(path) = self.path(e).filter(|p| p.deep)
            && self.known.types.of(e, self.locals).is_some_and(|t| self.known.is_small(&t))
        {
            self.uses.push(Use { path, at: at(e), field, lent: false });
        }
    }

    /// `&unit.data`, `&unit.data.clone()` or `unit.data`.
    fn found_shared(&mut self, e: &Expr) {
        let (on, lent) = match e {
            Expr::Reference(r) if r.mutability.is_none() => (shared_of(&r.expr).unwrap_or(&r.expr), true),
            e => (e, false),
        };
        let Expr::Field(f) = on else { return };
        let syn::Member::Named(name) = &f.member else { return };
        if let Some(path) = self.path(on).filter(|p| p.deep)
            && let Some(ty) = self.known.types.field(&path.of, &name.to_string())
            && type_name(ty).is_some_and(|n| n == "Rc")
            && element(ty).and_then(|t| type_name(&t)).is_some_and(|n| self.known.own.contains(&n))
            && !self.uses.iter().any(|u| inside(&at(on), &u.at))
        {
            self.uses.push(Use { path, at: at(e), field: None, lent });
        }
    }

    fn element(&mut self, e: &Expr) {
        let fits = match (self.known.names, e) {
            (Names::Parts, Expr::MethodCall(m)) => m.method != "unwrap",
            (names, e) => names != Names::Parts && matches!(e, Expr::Index(_)),
        };
        // `run.hunt()` is a hunt that has a name of its own.
        let own = |ty: Type| type_name(&ty).is_some_and(|n| self.known.own.contains(&n));
        if fits
            && (self.known.names != Names::Parts || self.known.types.of(e, self.locals).is_some_and(own))
            && let Some(path) = self.path(e)
        {
            self.elements.push((at(e), path));
        }
    }

    /// What is only there within `look`.
    fn within(&mut self, look: impl FnOnce(&mut Self)) {
        let known = self.scope.len();
        look(self);
        self.scope.truncate(known);
    }

    /// The place itself is what is needed, not what is there.
    fn place(&mut self, e: &'a Expr) {
        match e {
            Expr::Field(f) => self.place(&f.base),
            Expr::Index(i) => {
                self.element(e);
                self.place(&i.expr);
                self.visit_expr(&i.index);
            }
            Expr::Paren(p) => self.place(&p.expr),
            Expr::Path(_) => {}
            e => self.visit_expr(e),
        }
    }

    /// An expression that could be a block.
    fn space(&mut self, e: &'a Expr) {
        if !matches!(e, Expr::Block(_)) {
            let part = at(e);
            let parts = vec![Part { at: part.clone(), node: Node::Expr(e) }];
            self.spaces.push(Space { at: part, parts });
        }
        self.visit_expr(e);
    }
}

impl<'a> Visit<'a> for Look<'a> {
    fn visit_expr(&mut self, e: &'a Expr) {
        self.found(e, None);
        match e {
            Expr::If(i) => {
                self.within(|l| {
                    l.visit_expr(&i.cond);
                    l.visit_block(&i.then_branch);
                });
                if let Some((_, other)) = &i.else_branch {
                    self.visit_expr(other);
                }
            }
            Expr::While(w) => self.within(|l| {
                l.visit_expr(&w.cond);
                l.visit_block(&w.body);
            }),
            Expr::Let(l) => {
                self.visit_expr(&l.expr);
                self.bind(&l.pat, at(l).end);
            }
            Expr::ForLoop(f) => {
                self.visit_expr(&f.expr);
                self.within(|l| {
                    l.bind(&f.pat, at(&f.body).start);
                    l.visit_block(&f.body);
                });
            }
            Expr::Closure(c) => self.within(|l| {
                c.inputs.iter().for_each(|p| l.bind(p, at(&*c.body).start));
                if matches!(c.output, syn::ReturnType::Default) {
                    l.space(&c.body)
                } else {
                    l.visit_expr(&c.body)
                }
            }),
            Expr::Assign(a) => {
                self.visit_expr(&a.right);
                self.place(&a.left);
            }
            Expr::Binary(b) if is_assignment(&b.op) => {
                self.visit_expr(&b.right);
                self.place(&b.left);
            }
            Expr::Reference(r) => self.place(&r.expr),
            Expr::MethodCall(m) => {
                let changes = CHANGING.contains(&&*m.method.to_string());
                if changes {
                    self.place(&m.receiver)
                } else {
                    self.visit_expr(&m.receiver)
                }
                m.args.iter().for_each(|a| self.visit_expr(a));
            }
            Expr::Struct(s) => {
                for f in &s.fields {
                    if let (syn::Member::Named(name), true) = (&f.member, f.colon_token.is_some()) {
                        let from = self.uses.len();
                        self.visit_expr(&f.expr);
                        if let Some(u) = self.uses.get_mut(from).filter(|u| u.at == at(&f.expr)) {
                            u.field = Some((at(f), name.to_string()));
                        }
                    }
                }
                s.rest.iter().for_each(|r| self.visit_expr(r));
            }
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_arm(&mut self, a: &'a syn::Arm) {
        self.within(|l| {
            l.bind(&a.pat, at(&a.pat).end);
            a.guard.iter().for_each(|(_, g)| l.visit_expr(g));
            l.space(&a.body);
        });
    }

    fn visit_block(&mut self, b: &'a Block) {
        let parts = b.stmts.iter().map(|s| Part { at: at(s), node: Node::Stmt(s) }).collect();
        self.spaces.push(Space { at: at(b), parts });
        self.within(|l| b.stmts.iter().for_each(|s| l.visit_stmt(s)));
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        let mut stands_for = None;
        if let Some(init) = &l.init {
            self.visit_expr(&init.expr);
            if let Expr::Reference(r) = &*init.expr {
                stands_for = self.path(&r.expr);
            }
            init.diverge.iter().for_each(|(_, other)| self.visit_expr(other));
        }
        self.bind(&l.pat, at(l).end);
        if let (Pat::Ident(_), Some(b)) = (&l.pat, self.scope.last_mut()) {
            b.stands_for = stands_for;
        }
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        arguments(m).into_iter().flatten().for_each(|e| self.visit_expr(e));
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "type UnitId = usize;\ntype BodyId = usize;\n
struct Unit {\nbody: BodyId,\ntarget: Option<UnitId>,\n}\n
struct Body {\nx: i32,\nhealth: i32,\n}\n
struct World {\nunits: Vec<Unit>,\nbodies: Vec<Body>,\n}\n\n";

    fn check(old: &str, new: &str) {
        let done = steady(&format!("{HEAD}{old}"), &HashSet::new());
        assert_eq!(done.as_deref().map(|t| t.strip_prefix(HEAD).unwrap()).unwrap_or(old), new);
    }

    #[test]
    fn what_stays_is_read_once() {
        check(
            "fn hit(unit: UnitId, world: &mut World) {
world.bodies[world.units[unit].body].health -= 1;
world.bodies[world.units[unit].body].x += 2;
}\n",
            "fn hit(unit: UnitId, world: &mut World) {
let body = world.units[unit].body;
world.bodies[body].health -= 1;
world.bodies[body].x += 2;
}\n",
        );
    }

    #[test]
    fn what_a_call_changes_is_read_again() {
        let aim = "fn aim(unit: UnitId, world: &mut World) {\nworld.units[unit].target = None;\n}\n\n";
        check(
            &format!(
                "{aim}fn look(unit: UnitId, world: &mut World) {{
println!(\"{{:?}} {{:?}}\", world.units[unit].target, world.units[unit].target);
aim(unit, world);
println!(\"{{:?}}\", world.units[unit].target);
}}\n"
            ),
            &format!(
                "{aim}fn look(unit: UnitId, world: &mut World) {{
let target = world.units[unit].target;
println!(\"{{:?}} {{:?}}\", target, target);
aim(unit, world);
println!(\"{{:?}}\", world.units[unit].target);
}}\n"
            ),
        );
    }

    #[test]
    fn a_name_says_what_it_was_given_for() {
        let text = "fn last(mut at: UnitId, units: &[Unit]) -> BodyId {
let unit = &units[at];
if unit.target.is_none() {
return unit.body;
}
while units[at].body == 1 {
at = units[at].target.unwrap();
}
units[at].body
}\n";
        check(text, text);
    }

    #[test]
    fn what_one_arm_changes_is_the_same_in_another() {
        let arm =
            |n: i32| format!("{n} => {{\nworld.units.clear();\nmove_by(world.units[unit].body, {n});\n}}\n");
        let early = |n: i32| {
            format!("{n} => {{\nmove_by(world.units[unit].body, {n});\nworld.units[unit].body = {n};\n}}\n")
        };
        let head = "fn go(unit: UnitId, way: i32, world: &mut World) {\n";
        check(
            &format!("{head}match way {{\n{}{}{}{}_ => {{}}\n}}\n}}\n", early(1), arm(2), early(3), early(4)),
            &format!(
                "{head}let body = world.units[unit].body;\nmatch way {{\n{}{}{}{}_ => {{}}\n}}\n}}\n",
                early(1).replacen("world.units[unit].body", "body", 1),
                arm(2),
                early(3).replacen("world.units[unit].body", "body", 1),
                early(4).replacen("world.units[unit].body", "body", 1)
            ),
        );
    }

    #[test]
    fn a_name_that_two_arms_have_is_one_before_them() {
        check(
            "fn go(unit: UnitId, way: i32, world: &mut World) {
match way {
1 => {
let body = world.units[unit].body;
world.bodies[body].x = 0;
}
2 => world.bodies[world.units[unit].body].x = 1,
_ => {
let body = world.units[unit].body;
world.bodies[body].x = 2;
}
}
}\n",
            "fn go(unit: UnitId, way: i32, world: &mut World) {
let body = world.units[unit].body;
match way {
1 => {
world.bodies[body].x = 0;
}
2 => world.bodies[body].x = 1,
_ => {
world.bodies[body].x = 2;
}
}
}\n",
        );
    }

    #[test]
    fn what_is_shared_has_a_name() {
        let head = "type UnitId = usize;
struct Data { speed: i32, reach: i32 }
struct Unit { data: Rc<Data>, x: i32 }
struct World { units: Vec<Unit> }
";
        let text = |name: &str, one: &str, lent: &str| {
            format!(
                "{head}fn go(unit: UnitId, world: &mut World) {{
if world.units[unit].x > 0 {{
{name}step({one}.speed, world);
step({one}.reach, world);
show({lent});
}}
}}
"
            )
        };
        let data = "world.units[unit].data";
        let old = text("", data, "&world.units[unit].data.clone()");
        let new = shared(&old, true, &HashSet::new()).unwrap();
        assert_eq!(new, text("let data = &world.units[unit].data;\n", "data", "data"));
        let new = shared(&old, false, &HashSet::new()).unwrap();
        assert_eq!(new, text("let data = world.units[unit].data.clone();\n", "data", "&data"));
        let few = text("", data, "0");
        assert_eq!(shared(&few, true, &HashSet::new()), None);
    }

    #[test]
    fn what_a_loop_changes_is_not_taken_out_of_it() {
        let text = "fn all(unit: UnitId, world: &mut World) {
while world.bodies[unit].health > 0 {
world.bodies[unit].health -= 1;
}
}\n";
        check(text, text);
    }
}
