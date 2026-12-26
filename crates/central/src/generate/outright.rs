//! What is there gets a name. Where code tests whether something is there and then takes it out each
//! time that it needs it, the test does both, `if let Some(engine) = &mut self.engine`, and where it
//! takes the same thing out again and again, it does so once: `let engine = self.engine.as_mut().unwrap();`.
//! So does what only one kind of a thing has, which a function finds, where code knows the kind: the arm
//! of a `match` names it, `Kind::Wall(wall) => wall.cracks += 1`, or a test, or a `let`.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, is_assignment, names_in, parsed};
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::{Block, Expr, Stmt};

/// Library methods that change what they are called on.
const CHANGING: &str = " push push_back push_front push_str pop pop_back pop_front insert remove \
    swap_remove clear retain retain_mut sort sort_by sort_by_key sort_unstable sort_unstable_by \
    extend extend_from_slice truncate drain swap reverse resize resize_with entry iter_mut get_mut \
    as_mut as_deref_mut take replace append dedup fill split_off split_at_mut values_mut last_mut \
    first_mut chunks_mut get_or_insert_with rotate_left rotate_right copy_from_slice next next_back \
    write_str write_fmt write_all flush read_line insert_mut or_insert ";

/// The longest block that is there twice where one of several tests becomes a pattern.
const SHORT: usize = 40;

/// The program with names for what is there. Those at the places in `refused` are left alone. Each
/// begins and ends with a mark, by which [`refuses`] finds it again.
pub fn outright(text: &str, refused: &HashSet<usize>) -> Option<String> {
    let file = parsed(text)?;
    let mut changing = Changing { kinds: kinds(&file), ..Changing::default() };
    for (_, _, sig, _) in all_functions(&file) {
        let name = sig.ident.to_string();
        let lends = |t: &syn::Type| matches!(t, syn::Type::Reference(r) if r.mutability.is_some());
        for p in &sig.inputs {
            match p {
                syn::FnArg::Receiver(r) if r.mutability.is_some() && r.reference.is_some() => {
                    changing.this.insert(name.clone());
                }
                syn::FnArg::Typed(t) if lends(&t.ty) => _ = changing.given.insert(name.clone()),
                _ => {}
            }
        }
        changing.known.insert(name);
    }
    let mut step = Step {
        text,
        changing: &changing,
        refused,
        edits: Edits::new(text),
        swaps: Vec::new(),
        words: HashSet::new(),
        given: Vec::new(),
        done: HashSet::new(),
        seen: HashSet::new(),
        found: false,
    };
    for (_, _, sig, block) in all_functions(&file) {
        if changing.kinds.is_empty() && !text[at(block)].contains("unwrap()") {
            continue;
        }
        step.words.clear();
        step.given.clear();
        names_in(sig.to_token_stream(), &mut step.words);
        names_in(block.to_token_stream(), &mut step.words);
        step.block(block);
    }
    if !step.found {
        return None;
    }
    // One that is in another comes first.
    step.swaps.sort_by_key(|(all, ..)| all.len());
    let mut edits = step.edits;
    for (all, head, there, not) in step.swaps {
        let new = format!("if {head} {} else {}", edits.rendered(&there), edits.rendered(&not));
        edits.instead(all, new);
    }
    Some(edits.rendered(&(0..text.len())))
}

/// The marks around what the name at the place `key` is for.
pub fn marks(key: usize) -> (String, String) {
    (format!("/*+{key}+*/"), format!("/*-{key}-*/"))
}

/// Which of the names in a text that [`outright`] gave rustc has something against, by the places that
/// it names.
pub fn refuses(text: &str, places: &[(usize, usize)]) -> Option<Vec<usize>> {
    let mut names: Vec<(usize, At, At)> = Vec::new();
    for (i, _) in text.match_indices("/*+") {
        let key: usize = text[i + 3..].split('+').next()?.parse().ok()?;
        let line = text[..i].rfind('\n').map_or(0, |n| n + 1);
        let end = i + text[i..].find('\n').unwrap_or(text.len() - i);
        let last = text[i..].find(&marks(key).1).map_or(end, |l| i + l);
        names.push((key, line..end, line..last));
    }
    let touches = |a: &At| places.iter().any(|p| p.0 < a.end && a.start < p.1);
    let at_name: Vec<usize> = names.iter().filter(|n| touches(&n.1)).map(|n| n.0).collect();
    if !at_name.is_empty() {
        return Some(at_name);
    }
    let around = names.iter().filter(|n| touches(&n.2)).min_by_key(|n| n.2.len())?;
    Some(vec![around.0])
}

/// The text without the marks.
pub fn unmarked(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = ["/*+", "/*-"].iter().filter_map(|m| rest.find(m)).min() {
        let end = i + rest[i..].find("*/").map_or(rest.len() - i, |e| e + 2);
        out.push_str(&rest[..i]);
        rest = &rest[end..];
    }
    out + rest
}

/// What the functions of the program change, by their names.
#[derive(Default)]
struct Changing {
    /// Those that change the object they run on.
    this: HashSet<String>,
    /// Those that change something else that they are given.
    given: HashSet<String>,
    known: HashSet<String>,
    /// Those that give what only one kind of a thing has, and the same to change it: `wall_mut`.
    kinds: HashMap<String, Kind>,
}

/// What a function finds that gives what only one kind of a thing has.
struct Kind {
    /// The function that lends it without a change.
    name: String,
    changes: bool,
    /// The pattern for the kind, without what is in it: `EntityKind::Wall`.
    path: String,
    /// The thing has a field that says what kind it is of, and is not the kind itself.
    beside: bool,
}

/// The functions of the program that do nothing but find what only one kind of a thing has.
fn kinds(file: &syn::File) -> HashMap<String, Kind> {
    let mut out: HashMap<String, Kind> = HashMap::new();
    let mut others: HashSet<String> = HashSet::new();
    for (of, _, sig, block) in all_functions(file) {
        let name = sig.ident.to_string();
        match kind(&of, &name, block).filter(|_| sig.inputs.len() == 1) {
            // Two of one name say nothing about what they are called on.
            Some(kind) => {
                if let Some(other) = out.insert(name.clone(), kind)
                    && other.path != out[&name].path
                {
                    others.insert(name);
                }
            }
            None => _ = others.insert(name),
        }
    }
    let both = |k: &Kind| others.contains(&k.name) || others.contains(&format!("{}_mut", k.name));
    out.retain(|_, k| !both(k));
    out
}

/// `match &self.kind { EntityKind::Wall(wall) => wall, _ => unreachable!() }`
fn kind(of: &str, name: &str, block: &Block) -> Option<Kind> {
    let [Stmt::Expr(Expr::Match(m), None)] = &block.stmts[..] else { return None };
    let [one, other] = &m.arms[..] else { return None };
    let syn::Pat::TupleStruct(p) = &one.pat else { return None };
    let bound = match p.elems.first()? {
        syn::Pat::Ident(i) if p.elems.len() == 1 && i.by_ref.is_none() => &i.ident,
        _ => return None,
    };
    let fails = matches!(&*other.body, Expr::Macro(m) if m.mac.path.is_ident("unreachable"));
    if !fails
        || !matches!(&other.pat, syn::Pat::Wild(_))
        || !super::syntax::is_name(&one.body, &bound.to_string())
    {
        return None;
    }
    let about = match &*m.expr {
        Expr::Reference(r) => &*r.expr,
        e => e,
    };
    let beside = match about {
        Expr::Field(f) if super::syntax::is_name(&f.base, "self") => {
            matches!(&f.member, syn::Member::Named(n) if n == "kind").then_some(true)?
        }
        e if super::syntax::is_name(e, "self") => false,
        _ => return None,
    };
    let path = p.path.to_token_stream().to_string().replace(' ', "");
    let path = path.strip_prefix("Self::").map(|v| format!("{of}::{v}")).unwrap_or(path);
    let bare = name.strip_suffix("_mut");
    Some(Kind { name: bare.unwrap_or(name).to_string(), changes: bare.is_some(), path, beside })
}

/// How code takes out what is there.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Way {
    /// `x.unwrap()`: a copy, or the thing itself.
    Out,
    /// `x.as_ref().unwrap()`, and `x.clone().unwrap()`, which is a copy of that.
    Lent,
    /// `x.as_deref().unwrap()`
    Deref,
    /// `x.wall()`, for what only a wall has.
    Kind,
}

struct Use<'t> {
    /// The place, as it is written, and the way.
    of: (String, Way),
    /// What only one kind of a thing has, if the place is in that.
    on: Option<(String, Way)>,
    place: Place<'t>,
    changes: bool,
    /// Whether the code makes a copy of what is there: `x.clone().unwrap()`.
    clones: bool,
    all: At,
    /// It is worked out whenever the statement is.
    sure: bool,
    /// The outermost loop in the statement that it is in.
    within: Option<At>,
}

/// The parts of a place, `self` and `engine` in `self.engine`. What a list has at an index is the list.
type Chain = Vec<String>;

struct Access {
    chain: Chain,
    writes: bool,
    /// When that happens: the end of an assignment, for what is on its left. A name that is given to
    /// something else matters at any time.
    when: usize,
    within: Option<At>,
}

/// What a part of a function does with places.
#[derive(Default)]
struct Found<'t> {
    uses: Vec<Use<'t>>,
    accesses: Vec<Access>,
}

/// A place that can have something in it.
struct Place<'a> {
    /// As it is written.
    text: &'a str,
    chain: Chain,
    /// The places that say which one it is: `i` for `list[i]`.
    depends: Vec<Chain>,
    /// What to call it.
    name: String,
}

impl<'a> Place<'a> {
    fn of(text: &'a str, changing: &Changing, e: &Expr) -> Option<Place<'a>> {
        let name = match e {
            Expr::Path(p) => p.path.get_ident()?.to_string(),
            Expr::Field(f) => match &f.member {
                syn::Member::Named(n) => n.to_string(),
                syn::Member::Unnamed(_) => return None,
            },
            _ => return None,
        };
        Place::called(text, changing, e, name)
    }

    fn called(text: &'a str, changing: &Changing, e: &Expr, name: String) -> Option<Place<'a>> {
        let mut depends = Vec::new();
        let (chain, _) = parts(e, changing, &mut depends)?;
        Some(Place { text: &text[at(e)], chain, depends, name })
    }

    /// A local, or what the function is given.
    fn is_local(&self) -> bool {
        self.text == self.name
    }
}

/// The parts of a place, and whether more could follow.
fn parts(e: &Expr, changing: &Changing, depends: &mut Vec<Chain>) -> Option<(Chain, bool)> {
    match e {
        Expr::Path(p) => p.path.get_ident().map(|i| (vec![i.to_string()], true)),
        Expr::Field(f) => {
            let (mut chain, open) = parts(&f.base, changing, depends)?;
            if open {
                chain.push(f.member.to_token_stream().to_string());
            }
            Some((chain, open))
        }
        Expr::Index(i) => {
            let (chain, _) = parts(&i.expr, changing, depends)?;
            let index = if let Expr::Cast(c) = &*i.index { &c.expr } else { &i.index };
            if !matches!(&**index, Expr::Lit(_)) {
                let (index, _) = parts(index, changing, depends)?;
                depends.push(index);
            }
            Some((chain, false))
        }
        // What only one kind of a thing has is a part of the thing.
        Expr::MethodCall(c) if c.args.is_empty() => {
            let lends = |k: &Kind| !k.changes;
            changing.kinds.get(&c.method.to_string()).filter(|k| lends(k))?;
            Some((parts(&c.receiver, changing, depends)?.0, false))
        }
        _ => None,
    }
}

/// What the uses of what only the kind has go by, of the thing at the place.
fn kind_at(place: &str, name: &str) -> String {
    format!("{}.{name}", place.split_whitespace().collect::<String>())
}

/// Whether one of the places is in the other.
fn meet(a: &[String], b: &[String]) -> bool {
    a.iter().zip(b).all(|(a, b)| a == b)
}

/// The place that a call takes out what is there from, the way, whether to change it, and whether that
/// makes a copy.
fn taken(e: &Expr) -> Option<(&Expr, Way, bool, bool)> {
    let method =
        |e: &Expr, name: &str| matches!(e, Expr::MethodCall(c) if c.method == name && c.args.is_empty());
    let Expr::MethodCall(c) = e else { return None };
    if !method(e, "unwrap") {
        return None;
    }
    let ways = [
        ("as_ref", Way::Lent, false, false),
        ("as_mut", Way::Lent, true, false),
        ("as_deref", Way::Deref, false, false),
        ("as_deref_mut", Way::Deref, true, false),
        ("clone", Way::Lent, false, true),
    ];
    let way = ways.into_iter().find(|(name, ..)| method(&c.receiver, name));
    let (place, way, changes, clones) = match (way, &*c.receiver) {
        (Some((_, way, changes, clones)), Expr::MethodCall(inner)) => {
            (&*inner.receiver, way, changes, clones)
        }
        _ => (&*c.receiver, Way::Out, false, false),
    };
    matches!(place, Expr::Path(_) | Expr::Field(_)).then_some((place, way, changes, clones))
}

/// `self.units[i].wall()` in `self.units[i].wall().parts.left`.
fn inner(e: &Expr) -> Option<&Expr> {
    match e {
        Expr::Field(f) => inner(&f.base),
        Expr::Index(i) => inner(&i.expr),
        Expr::MethodCall(_) => Some(e),
        _ => None,
    }
}

/// Walks through code in the order in which it runs.
struct Look<'a> {
    text: &'a str,
    changing: &'a Changing,
    found: Found<'a>,
    sure: bool,
    within: Option<At>,
}

impl<'t> Look<'t> {
    fn found(text: &'t str, changing: &'t Changing, look: impl FnOnce(&mut Look<'t>)) -> Found<'t> {
        let mut l = Look { text, changing, found: Found::default(), sure: true, within: None };
        look(&mut l);
        l.found
    }

    /// A place that is read, or changed when the code gets to `changes`.
    fn place(&mut self, e: &Expr, changes: Option<usize>, mut outer: Chain) {
        if taken(e).is_some() || self.kind(e).is_some() {
            return self.visit_expr(e);
        }
        match e {
            Expr::Paren(p) => self.place(&p.expr, changes, outer),
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => self.place(&u.expr, changes, outer),
            Expr::Field(f) => {
                outer.push(f.member.to_token_stream().to_string());
                self.place(&f.base, changes, outer);
            }
            Expr::Index(i) => {
                self.visit_expr(&i.index);
                self.place(&i.expr, changes, Vec::new());
            }
            Expr::Path(p) => {
                let Some(name) = p.path.get_ident() else { return };
                outer.push(name.to_string());
                outer.reverse();
                self.access(outer, changes.is_some(), changes.unwrap_or(at(e).start));
            }
            _ => self.visit_expr(e),
        }
    }

    /// The place of the thing in `self.entities[id].wall()`, how to say what is asked for, and
    /// whether to change it.
    fn kind(&self, e: &Expr) -> Option<(Place<'t>, String, bool)> {
        let Expr::MethodCall(c) = e else { return None };
        let kind = self.changing.kinds.get(&c.method.to_string()).filter(|_| c.args.is_empty())?;
        let place = Place::called(self.text, self.changing, &c.receiver, kind.name.clone())?;
        let what = kind_at(place.text, &kind.name);
        Some((place, what, kind.changes))
    }

    fn access(&mut self, chain: Chain, writes: bool, when: usize) {
        self.found.accesses.push(Access { chain, writes, when, within: self.within.clone() });
    }

    /// What a function is given: a place by itself is lent as the function wants it.
    fn arguments<'e>(&mut self, args: impl IntoIterator<Item = &'e Expr>, changes: Option<usize>) {
        for a in args {
            self.place(a, changes, Vec::new());
        }
    }

    /// Code that may not run, or not only once.
    fn perhaps(&mut self, again: Option<At>, look: impl FnOnce(&mut Self)) {
        let (sure, within) = (self.sure, self.within.clone());
        self.sure = false;
        self.within = self.within.take().or(again);
        look(self);
        (self.sure, self.within) = (sure, within);
    }
}

impl<'a> Visit<'a> for Look<'_> {
    fn visit_expr(&mut self, e: &'a Expr) {
        if let Some((place, way, changes, clones)) = taken(e)
            && let Some(p) = Place::of(self.text, self.changing, place)
        {
            let of = (p.text.split_whitespace().collect(), way);
            let within = self.within.clone();
            let on = inner(place).and_then(|on| {
                self.visit_expr(on);
                self.kind(on).map(|(_, what, _)| (what, Way::Kind))
            });
            let all = at(e);
            self.found.uses.push(Use { of, on, place: p, changes, clones, all, sure: self.sure, within });
            return;
        }
        if let Some((place, what, changes)) = self.kind(e) {
            place.depends.iter().for_each(|d| self.access(d.clone(), false, at(e).start));
            let (all, within) = (at(e), self.within.clone());
            let of = (what, Way::Kind);
            let sure = self.sure;
            self.found.uses.push(Use { of, on: None, place, changes, clones: false, all, sure, within });
            return;
        }
        let end = at(e).end;
        match e {
            Expr::Assign(a) => {
                self.visit_expr(&a.right);
                self.place(&a.left, Some(end), Vec::new());
            }
            Expr::Binary(b) if is_assignment(&b.op) => {
                self.visit_expr(&b.right);
                self.place(&b.left, Some(end), Vec::new());
            }
            Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) => {
                self.visit_expr(&b.left);
                self.perhaps(None, |l| l.visit_expr(&b.right));
            }
            Expr::Reference(r) => self.place(&r.expr, r.mutability.map(|_| end), Vec::new()),
            Expr::MethodCall(c) => {
                let name = c.method.to_string();
                let library = !self.changing.known.contains(&name) && CHANGING.contains(&format!(" {name} "));
                let this = library || self.changing.this.contains(&name);
                self.place(&c.receiver, this.then_some(end), Vec::new());
                self.arguments(&c.args, self.changing.given.contains(&name).then_some(end));
            }
            Expr::Call(c) => {
                let name = match &*c.func {
                    Expr::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
                    _ => None,
                };
                let library = matches!(&*c.func, Expr::Path(p) if p.path.segments.len() > 1);
                let changes = name.is_none_or(|n| {
                    let value = n.starts_with(char::is_uppercase);
                    self.changing.given.contains(&n)
                        || !(self.changing.known.contains(&n) || value || library)
                });
                self.arguments(&c.args, changes.then_some(end));
                self.place(&c.func, None, Vec::new());
            }
            Expr::Field(_) | Expr::Index(_) | Expr::Path(_) | Expr::Paren(_) => {
                self.place(e, None, Vec::new());
            }
            Expr::Unary(u) if matches!(u.op, syn::UnOp::Deref(_)) => self.place(e, None, Vec::new()),
            Expr::If(i) => {
                self.visit_expr(&i.cond);
                self.perhaps(None, |l| {
                    l.visit_block(&i.then_branch);
                    i.else_branch.iter().for_each(|(_, e)| l.visit_expr(e));
                });
            }
            Expr::Match(m) => {
                self.visit_expr(&m.expr);
                self.perhaps(None, |l| m.arms.iter().for_each(|a| l.visit_arm(a)));
            }
            Expr::While(w) => self.perhaps(Some(at(e)), |l| visit::visit_expr_while(l, w)),
            Expr::Loop(w) => self.perhaps(Some(at(e)), |l| visit::visit_expr_loop(l, w)),
            Expr::ForLoop(f) => {
                self.visit_expr(&f.expr);
                self.perhaps(Some(at(e)), |l| {
                    l.visit_pat(&f.pat);
                    l.visit_block(&f.body);
                });
            }
            Expr::Closure(c) => self.perhaps(Some(at(e)), |l| visit::visit_expr_closure(l, c)),
            _ => visit::visit_expr(self, e),
        }
    }

    fn visit_local(&mut self, l: &'a syn::Local) {
        if let Some(init) = &l.init {
            self.visit_expr(&init.expr);
            if let Some((_, e)) = &init.diverge {
                self.perhaps(None, |l| l.visit_expr(e));
            }
        }
        self.visit_pat(&l.pat);
    }

    fn visit_pat_ident(&mut self, p: &'a syn::PatIdent) {
        self.access(vec![p.ident.to_string()], true, 0);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        let writes = m.path.is_ident("write") || m.path.is_ident("writeln");
        match arguments(m) {
            Some(args) => {
                let first = usize::from(writes);
                self.arguments(args.iter().take(first).copied(), Some(at(m).end));
                self.arguments(args.iter().skip(first).copied(), None);
            }
            // There is no telling what this does.
            None => self.access(Vec::new(), true, 0),
        }
    }

    fn visit_item(&mut self, _: &'a syn::Item) {}
}

struct Step<'a, 't> {
    text: &'t str,
    changing: &'a Changing,
    refused: &'a HashSet<usize>,
    edits: Edits<'t>,
    /// Tests whose two sides change places: all of each, its new head, and the sides.
    swaps: Vec<(At, String, At, At)>,
    /// The names in the function, and those that are given in it, with what for and where they hold.
    words: HashSet<String>,
    given: Vec<(String, (String, Way), At)>,
    /// Where the uses start that have a name already.
    done: HashSet<usize>,
    /// Where the matches start that have been looked at.
    seen: HashSet<usize>,
    found: bool,
}

/// How often something is taken out before it gets a name, which a local has already.
fn often(way: Way, place: &Place) -> usize {
    if way == Way::Out && !place.is_local() { 3 } else { 2 }
}

impl Step<'_, '_> {
    /// How often the place is asked for in the code, and whether to change it, if it can have a name
    /// for as long as that. `text` is how it is written there, without spaces.
    fn fits(&self, code: &[Found], place: &Place, of: &(String, Way)) -> Option<(usize, bool)> {
        let open = |u: &&Use| u.of == *of && !self.done.contains(&u.all.start);
        let uses: Vec<&Use> = code.iter().flat_map(|f| f.uses.iter().filter(open)).collect();
        let last = uses.iter().map(|u| u.all.end).max()?;
        let changes = uses.iter().any(|u| u.changes);
        if changes && of.1 == Way::Out {
            return None;
        }
        let while_used = |when: usize, within: &Option<At>| {
            when < last || within.is_some() && uses.iter().any(|u| u.within == *within)
        };
        let fits = |chain: &Chain, writes: bool, when: usize, within: &Option<At>| {
            let own = meet(chain, &place.chain) && (writes || changes || place.is_local());
            let other = writes && place.depends.iter().any(|d| meet(chain, d));
            !(own || other) || !while_used(when, within)
        };
        let all = code.iter().all(|f| {
            f.accesses.iter().all(|a| fits(&a.chain, a.writes, a.when, &a.within))
                && f.uses.iter().all(|u| {
                    u.of == *of
                        || u.on.as_ref() == Some(of)
                        || fits(&u.place.chain, u.changes, u.all.start, &u.within)
                })
        });
        all.then_some((uses.len(), changes))
    }

    /// The name for what is at the place, which holds in the code at `scope`. `known`: whether that
    /// code has the name for something else.
    fn name(
        &mut self,
        place: &Place,
        of: &(String, Way),
        scope: At,
        known: &dyn Fn(&str) -> bool,
    ) -> Option<String> {
        if place.is_local() {
            return Some(place.name.clone());
        }
        let root = place.chain.first().filter(|r| *r != "self" && r.len() + place.name.len() < 24);
        let long = root.map(|r| format!("{r}_{}", place.name));
        for name in std::iter::once(place.name.clone()).chain(long) {
            let meets = |a: &At| a.start < scope.end && scope.start < a.end;
            let mut others = self.given.iter().filter(|g| g.0 == name && meets(&g.2)).peekable();
            if others.peek().is_some() {
                if others.all(|g| g.1 == *of) {
                    return Some(name);
                }
            } else if !known(&name) {
                self.given.push((name.clone(), of.clone(), scope));
                return Some(name);
            }
        }
        None
    }

    /// Puts the name wherever the code takes out what is there. `own`: whether that is the thing itself,
    /// also where the code has made a copy.
    fn put(&mut self, code: &[Found], of: &(String, Way), name: &str, own: bool) {
        for u in code.iter().flat_map(|f| &f.uses).filter(|u| u.of == *of) {
            if self.done.insert(u.all.start) {
                // `x.unwrap();` was there only to find out.
                let line = |c: char| c == '\n' || c == ' ';
                let alone = self.text[..u.all.start].trim_end_matches(' ').ends_with('\n')
                    && self.text[u.all.end..].starts_with(";\n");
                if alone && self.text[..u.all.start].trim_end_matches(line).ends_with([';', '{', '}']) {
                    self.edits.put(u.all.start..u.all.end + 2, "");
                } else {
                    let copy = if u.clones && !own { ".clone()" } else { "" };
                    self.edits.put(u.all.clone(), format!("{name}{copy}"));
                }
            }
        }
        self.found = true;
    }

    /// The names for a list of statements, and then those for what is in them.
    fn block(&mut self, b: &Block) {
        if self.changing.kinds.is_empty() && !self.text[at(b)].contains("unwrap()") {
            return;
        }
        let code: Vec<Found> =
            b.stmts.iter().map(|s| Look::found(self.text, self.changing, |l| l.visit_stmt(s))).collect();
        for (i, s) in b.stmts.iter().enumerate() {
            self.leaves(b, i, s);
        }
        let mut names: Vec<(usize, &Use)> = Vec::new();
        for (i, f) in code.iter().enumerate() {
            for u in f.uses.iter().filter(|u| u.sure) {
                names.push((i, u));
            }
        }
        let words = std::cell::OnceCell::new();
        for (i, u) in names {
            if self.done.contains(&u.all.start) || self.refused.contains(&u.all.start) {
                continue;
            }
            let place = &u.place;
            let ends = (i..code.len()).rev().filter(|j| code[*j].uses.iter().any(|v| v.of == u.of));
            let fits = |j: usize| Some((j, self.fits(&code[i..=j], place, &u.of)?));
            let Some((j, (times, changes))) = ends.into_iter().find_map(fits) else { continue };
            // A local that is asked for as it is later on keeps its name.
            let later = || code[j + 1..].iter().any(|f| f.mentions(place));
            if times < often(u.of.1, place) || place.is_local() && later() {
                continue;
            }
            let known =
                |name: &str| words.get_or_init(|| words_of(&b.stmts))[i..].iter().any(|w| w.contains(name));
            let scope = at(&b.stmts[i]).start..at(b).end;
            let Some(name) = self.name(place, &u.of, scope, &known) else { continue };
            let (begins, ends) = marks(u.all.start);
            let how = match (u.of.1, changes) {
                (Way::Out, _) => ".unwrap()",
                (Way::Lent, false) => ".as_ref().unwrap()",
                (Way::Lent, true) => ".as_mut().unwrap()",
                (Way::Deref, false) => ".as_deref().unwrap()",
                (Way::Deref, true) => ".as_deref_mut().unwrap()",
                (Way::Kind, _) => &format!(".{}{}()", place.name, if changes { "_mut" } else { "" }),
            };
            let start = at(&b.stmts[i]).start;
            self.edits.put(start..start, format!("let {name} = {begins}{}{how};\n", place.text));
            let end = at(&b.stmts[j]).end;
            self.edits.put(end..end, ends);
            self.put(&code[i..=j], &u.of.clone(), &name, false);
        }
        for (i, s) in b.stmts.iter().enumerate() {
            if let Stmt::Expr(Expr::Match(m), _) = s {
                self.arms(m, Some(&b.stmts[i + 1..]));
            }
            Inside(self).visit_stmt(s);
        }
    }

    /// The name and the pattern for a test whether something is there, for the code after it: what
    /// goes after `let`.
    fn tested(&mut self, e: &Expr, code: &[Found], key: usize) -> Option<String> {
        if self.refused.contains(&key) {
            return None;
        }
        let place = Place::of(self.text, self.changing, e)?;
        let text: String = place.text.split_whitespace().collect();
        let mut ways: Vec<Way> =
            code.iter().flat_map(|f| &f.uses).filter(|u| u.of.0 == text).map(|u| u.of.1).collect();
        ways.sort_unstable();
        ways.dedup();
        let [way] = ways[..] else { return None };
        let of = (text, way);
        let (count, changes) = self.fits(code, &place, &of)?;
        if place.is_local() && code.iter().any(|f| f.mentions(&place)) {
            return None;
        }
        // One copy can be made by the test.
        let uses = || code.iter().flat_map(|f| &f.uses).filter(|u| u.of == of);
        let copied = count == 1 && uses().all(|u| u.clones && u.within.is_none());
        let words = std::mem::take(&mut self.words);
        let name = self.name(&place, &of, 0..self.text.len(), &|name| words.contains(name));
        self.words = words;
        let name = name?;
        self.put(code, &of, &name, copied);
        let (from, how) = match (way, changes) {
            _ if copied => ("", ".clone()"),
            (Way::Out, _) => ("", ""),
            (Way::Lent, false) => ("&", ""),
            (Way::Lent, true) => ("&mut ", ""),
            (Way::Deref, false) => ("", ".as_deref()"),
            (Way::Deref, true) => ("", ".as_deref_mut()"),
            (Way::Kind, _) => return None,
        };
        Some(format!("let Some({name}) = {}{from}{}{how}", marks(key).0, place.text))
    }

    /// `if engine.is_none() { return; }`, and what follows needs it: `let Some(engine) = engine else ..`,
    /// also where that is one of several tests that leave in the same few words.
    fn leaves(&mut self, b: &Block, i: usize, s: &Stmt) {
        let Stmt::Expr(Expr::If(test), semi) = s else { return };
        if test.else_branch.is_some() || !leaves(&test.then_branch) {
            return;
        }
        let mut tests = Vec::new();
        either(&test.cond, &mut tests);
        let then = at(&test.then_branch);
        let block = &self.text[then.clone()];
        if tests.len() > 1 && (block.len() > SHORT || block.contains('.')) {
            return;
        }
        let (text, changing) = (self.text, self.changing);
        for (n, c) in tests.iter().enumerate() {
            let Some(e) = asks(c, "is_none") else { continue };
            let place: String = text[at(e)].split_whitespace().collect();
            let look = |e: &&Expr| Look::found(text, changing, |l| l.visit_expr(e));
            let mut code: Vec<Found> = tests[n + 1..].iter().map(look).collect();
            let first = code.len();
            code.extend(b.stmts[i + 1..].iter().map(|s| Look::found(text, changing, |l| l.visit_stmt(s))));
            let ends = (0..code.len()).rev().filter(|j| code[*j].uses.iter().any(|u| u.of.0 == place));
            for j in ends.collect::<Vec<_>>() {
                // Where the last of them would not do, those before it can.
                let Some(head) = self.tested(e, &code[..=j], at(e).start) else { continue };
                let from = n.checked_sub(1).map_or(at(test).start, |n| at(tests[n]).end);
                let to = tests.get(n + 1).map_or(then.start, |t| at(*t).start);
                let before = if n > 0 { format!(" {block}\n") } else { String::new() };
                let after = if first > 0 { format!("{block};\nif ") } else { String::new() };
                self.edits.put(from..to, format!("{before}{head} else {after}"));
                if semi.is_none() && first == 0 {
                    self.edits.put(then.end..then.end, ";");
                }
                let end = j.checked_sub(first).map_or(then.end, |j| at(&b.stmts[i + 1 + j]).end);
                self.edits.put(end..end, marks(at(e).start).1);
                return;
            }
        }
    }

    /// `if engine.is_some() { .. }` and `while engine.is_some() { .. }`, and what is in there needs it.
    fn test(&mut self, cond: &Expr, then: &Block) {
        let mut all = Vec::new();
        conditions(cond, &mut all);
        for (i, c) in all.iter().enumerate() {
            let Some(e) = asks(c, "is_some") else { continue };
            let look = |f: &dyn Fn(&mut Look<'_>)| Look::found(self.text, self.changing, |l| f(l));
            let code: Vec<Found> = (all[i + 1..].iter().map(|c| look(&|l| l.visit_expr(c))))
                .chain(then.stmts.iter().map(|s| look(&|l| l.visit_stmt(s))))
                .collect();
            if let Some(head) = self.tested(e, &code, at(e).start) {
                self.edits.put(at(*c), head);
                let end = at(then).end - 1;
                self.edits.put(end..end, marks(at(e).start).1);
            }
        }
    }

    /// Names what only the kind has in the code that follows a pattern for it, as far as nothing is in
    /// the way: the name, whether something is changed through it, and the last piece of code that has it.
    /// `about`: how the code calls the thing.
    fn of_kind(
        &mut self,
        about: Place<'_>,
        path: &str,
        code: &[Found],
        (scope, words): (At, &HashSet<String>),
    ) -> Option<(String, bool, usize)> {
        let kind = self.changing.kinds.values().find(|k| k.path == path && !k.changes)?;
        let mut place = Place { name: kind.name.clone(), ..about };
        let of = (kind_at(place.text, &kind.name), Way::Kind);
        if kind.beside && !place.text.ends_with(']') {
            // The rest of the thing is not lent with it.
            place.chain.push("kind".to_string());
        }
        let ends = (0..code.len()).rev().filter(|j| code[*j].uses.iter().any(|u| u.of == of));
        let fits = |j: usize| Some((j, self.fits(&code[..=j], &place, &of)?.1));
        let (j, changes) = ends.into_iter().find_map(fits)?;
        if place.is_local() && code.iter().any(|f| f.mentions(&place)) {
            return None;
        }
        let name = self.name(&place, &of, scope, &|name| words.contains(name))?;
        self.put(&code[..=j], &of, &name, false);
        Some((name, changes, j))
    }

    /// `match self.entities[id].kind { Kind::Wall(_) => .. }`, where the arm asks for what a wall has.
    /// `after`: what follows the match, if it is a statement.
    fn arms(&mut self, m: &syn::ExprMatch, after: Option<&[Stmt]>) {
        self.seen.insert(at(m).start);
        let about = match &*m.expr {
            Expr::Reference(r) => &*r.expr,
            e => e,
        };
        // Without any names in the patterns it is all the same how the match gets the thing.
        let plain = m.arms.iter().all(|a| a.guard.is_none() && paths(&a.pat).is_some());
        let mut kinds = m.arms.iter().filter_map(|a| paths(&a.pat)).flatten();
        let Some(base) = kinds.find_map(|k| self.base(about, &k)).filter(|_| plain) else { return };
        let words: Vec<HashSet<String>> = m.arms.iter().map(|a| words_in(&a.body)).collect();
        let lent = after.and_then(|after| self.lent(m, base, after, &words));
        let mut any = None;
        for (a, words) in m.arms.iter().zip(&words) {
            let (key, all) = (at(&a.pat).start, paths(&a.pat).unwrap_or_default());
            let [path] = &all[..] else { continue };
            if self.refused.contains(&key) {
                continue;
            }
            let mut stmts = block_of(&a.body).unwrap_or_default();
            let mut place = Place::called(self.text, self.changing, base, String::new());
            if let Some((name, all, _)) = &lent
                && let Some(first) = stmts.first().filter(|s| all.contains(&at(*s)))
            {
                let start = at(first).start + self.text[at(first)].find(name).unwrap_or(0);
                let text = &self.text[start..start + name.len()];
                place =
                    Some(Place { text, chain: vec![name.clone()], depends: Vec::new(), name: String::new() });
                stmts = &stmts[1..];
            }
            let look = |f: &dyn Fn(&mut Look<'_>)| Look::found(self.text, self.changing, |l| f(l));
            let code: Vec<Found> = match block_of(&a.body) {
                Some(_) => stmts.iter().map(|s| look(&|l| l.visit_stmt(s))).collect(),
                None => vec![look(&|l| l.visit_expr(&a.body))],
            };
            let Some(place) = place else { continue };
            let scope = (at(&*a.body), words);
            let Some((name, changes, last)) = self.of_kind(place, path, &code, scope) else { continue };
            let (begins, ends) = marks(key);
            self.edits.put(at(&a.pat), format!("{path}({begins}{name})"));
            let end = stmts.get(last).map_or(at(&*a.body).end, |s| at(s).end);
            self.edits.put(end..end, ends);
            *any.get_or_insert(false) |= changes;
        }
        let Some(changes) = any else { return };
        let loan = |changes: bool| if changes { "&mut " } else { "&" };
        let Some((name, all, changed)) = lent else {
            self.edits.put(at(&*m.expr), format!("{}{}", loan(changes), &self.text[at(about)]));
            return;
        };
        let (start, of) = (at(m).start, &self.text[at(base)]);
        self.edits.put(start..start, format!("let {name} = {}{of};\n", loan(changes || changed)));
        let kind = &self.text[at(base).end..at(about).end];
        // A name for a loan is that loan already.
        let loan = if kind.is_empty() { "" } else { loan(changes) };
        self.edits.put(at(&*m.expr), format!("{loan}{name}{kind}"));
        for mut first in all {
            first.end += usize::from(self.text[first.end..].starts_with('\n'));
            self.edits.put(first, "");
        }
    }

    /// The name that arms give the thing as they begin, `let entity = &mut self.entities[id];`, where
    /// all of them can have it: those statements, and whether one of them changes the thing.
    fn lent(
        &self,
        m: &syn::ExprMatch,
        base: &Expr,
        after: &[Stmt],
        words: &[HashSet<String>],
    ) -> Option<(String, Vec<At>, bool)> {
        let of: String = self.text[at(base)].split_whitespace().collect();
        let (mut name, mut all, mut changed) = (None, Vec::new(), false);
        let mut others = Vec::new();
        for (a, words) in m.arms.iter().zip(words) {
            let first = block_of(&a.body).and_then(|b| b.first());
            let Some((n, changes)) = first.and_then(|s| loan(self.text, s, &of)) else {
                others.push(words);
                continue;
            };
            if name.get_or_insert_with(|| n.clone()) != &n {
                return None;
            }
            all.push(at(first?));
            changed |= changes;
        }
        let name = name?;
        let elsewhere = others.iter().any(|w| w.contains(&name))
            || words_of(after).iter().any(|w| w.contains(&name))
            || of == name;
        (!elsewhere).then_some((name, all, changed))
    }

    /// The thing whose kind is asked about, by a pattern with this path.
    fn base<'e>(&self, about: &'e Expr, path: &str) -> Option<&'e Expr> {
        let kind = self.changing.kinds.values().find(|k| k.path == path)?;
        match about {
            _ if !kind.beside => Some(about),
            Expr::Field(f) if matches!(&f.member, syn::Member::Named(n) if n == "kind") => Some(&f.base),
            _ => None,
        }
    }

    /// `if matches!(self.entities[id].kind, Kind::Wall(_)) { .. }`, where the code in there asks for what
    /// a wall has.
    fn is_kind(&mut self, cond: &Expr, then: &Block) {
        let mut all = Vec::new();
        conditions(cond, &mut all);
        for (i, c) in all.iter().enumerate() {
            let key = at(*c).start;
            let found = match c {
                Expr::Macro(m) if m.mac.path.is_ident("matches") => {
                    m.mac.parse_body_with(|p: syn::parse::ParseStream| {
                        let about: Expr = p.parse()?;
                        p.parse::<syn::Token![,]>()?;
                        Ok((about, syn::Pat::parse_multi(p)?))
                    })
                }
                Expr::Let(l) => Ok(((*l.expr).clone(), (*l.pat).clone())),
                _ => continue,
            };
            let Ok((about, pat)) = found else { continue };
            let about = match &about {
                Expr::Reference(r) => &*r.expr,
                e => e,
            };
            let kinds = paths(&pat).unwrap_or_default();
            let [path] = &kinds[..] else { continue };
            let Some(base) = self.base(about, path).filter(|_| !self.refused.contains(&key)) else {
                continue;
            };
            let look = |f: &dyn Fn(&mut Look<'_>)| Look::found(self.text, self.changing, |l| f(l));
            let code: Vec<Found> = (all[i + 1..].iter().map(|c| look(&|l| l.visit_expr(c))))
                .chain(then.stmts.iter().map(|s| look(&|l| l.visit_stmt(s))))
                .collect();
            let Some(place) = Place::called(self.text, self.changing, base, String::new()) else { continue };
            let mut words = HashSet::new();
            all[i + 1..].iter().for_each(|c| names_in(c.to_token_stream(), &mut words));
            names_in(then.to_token_stream(), &mut words);
            let scope = (at(*c).end..at(then).end, &words);
            let Some((name, changes, last)) = self.of_kind(place, path, &code, scope) else { continue };
            let (begins, ends) = marks(key);
            let loan = if changes { "&mut " } else { "&" };
            let new = format!("let {path}({begins}{name}) = {loan}{}", &self.text[at(about)]);
            self.edits.put(at(*c), new);
            let end = match (last + 1).checked_sub(all.len() - i) {
                Some(n) => at(&then.stmts[n]).end,
                None => at(all[i + 1 + last]).end,
            };
            self.edits.put(end..end, ends);
        }
    }

    /// `if engine.is_none() { .. } else { .. }`, the other way around.
    fn turned(&mut self, test: &syn::ExprIf) {
        let Some(e) = asks(&test.cond, "is_none") else { return };
        let Some((_, other)) = &test.else_branch else { return };
        let Expr::Block(other) = &**other else { return };
        let look = |s: &Stmt| Look::found(self.text, self.changing, |l| l.visit_stmt(s));
        let code: Vec<Found> = other.block.stmts.iter().map(look).collect();
        if let Some(head) = self.tested(e, &code, at(e).start) {
            let end = at(&other.block).end - 1;
            self.edits.put(end..end, marks(at(e).start).1);
            self.swaps.push((at(test), head, at(&other.block), at(&test.then_branch)));
        }
    }
}

impl Found<'_> {
    /// Whether the code asks for the place in another way than by taking out what is there.
    fn mentions(&self, place: &Place) -> bool {
        self.accesses.iter().any(|a| meet(&a.chain, &place.chain))
    }
}

/// The kinds that a pattern is for, if it gives nothing a name; none for one that is for all.
fn paths(p: &syn::Pat) -> Option<Vec<String>> {
    let path = |p: &syn::Path| Some(vec![p.to_token_stream().to_string().replace(' ', "")]);
    match p {
        syn::Pat::Wild(_) => Some(Vec::new()),
        syn::Pat::Path(p) => path(&p.path),
        syn::Pat::TupleStruct(t)
            if t.elems.iter().all(|e| matches!(e, syn::Pat::Wild(_) | syn::Pat::Rest(_))) =>
        {
            path(&t.path)
        }
        syn::Pat::Struct(s) if s.fields.is_empty() => path(&s.path),
        syn::Pat::Or(o) => {
            let all: Option<Vec<_>> = o.cases.iter().map(paths).collect();
            Some(all?.concat())
        }
        _ => None,
    }
}

/// `engine` in `engine.is_some()`.
fn asks<'e>(e: &'e Expr, what: &str) -> Option<&'e Expr> {
    match e {
        Expr::Paren(p) => asks(&p.expr, what),
        Expr::MethodCall(c) if c.method == what && c.args.is_empty() => Some(&c.receiver),
        _ => None,
    }
}

/// What has to hold together.
fn conditions<'e>(e: &'e Expr, out: &mut Vec<&'e Expr>) {
    match e {
        Expr::Binary(b) if matches!(b.op, syn::BinOp::And(_)) => {
            conditions(&b.left, out);
            conditions(&b.right, out);
        }
        _ => out.push(e),
    }
}

/// Whether the code never goes on after the block.
pub fn leaves(b: &Block) -> bool {
    match b.stmts.last() {
        Some(Stmt::Expr(Expr::Return(_) | Expr::Break(_) | Expr::Continue(_), _)) => true,
        Some(Stmt::Macro(m)) => ["panic", "unreachable", "todo"].iter().any(|n| m.mac.path.is_ident(n)),
        _ => false,
    }
}

/// The tests of which one is enough.
fn either<'e>(e: &'e Expr, out: &mut Vec<&'e Expr>) {
    match e {
        Expr::Binary(b) if matches!(b.op, syn::BinOp::Or(_)) => {
            either(&b.left, out);
            either(&b.right, out);
        }
        _ => out.push(e),
    }
}

/// The names in each of the statements.
fn words_of(stmts: &[Stmt]) -> Vec<HashSet<String>> {
    stmts.iter().map(words_in).collect()
}

fn words_in(code: &impl ToTokens) -> HashSet<String> {
    let mut words = HashSet::new();
    names_in(code.to_token_stream(), &mut words);
    words
}

fn block_of(e: &Expr) -> Option<&[Stmt]> {
    match e {
        Expr::Block(b) if b.label.is_none() => Some(&b.block.stmts),
        _ => None,
    }
}

/// `let entity = &mut self.entities[id];`: the name, and whether it is to change it.
fn loan(text: &str, s: &Stmt, of: &str) -> Option<(String, bool)> {
    let Stmt::Local(syn::Local { pat: syn::Pat::Ident(name), init: Some(init), .. }) = s else { return None };
    let Expr::Reference(r) = &*init.expr else { return None };
    let same = text[at(&*r.expr)].split_whitespace().collect::<String>() == of;
    (same && init.diverge.is_none() && name.mutability.is_none() && name.by_ref.is_none())
        .then(|| (name.ident.to_string(), r.mutability.is_some()))
}

/// Finds the tests and the lists of statements in a statement.
struct Inside<'s, 'a, 't>(&'s mut Step<'a, 't>);

impl<'e> Visit<'e> for Inside<'_, '_, '_> {
    fn visit_expr_match(&mut self, m: &'e syn::ExprMatch) {
        // One that is a statement has been looked at.
        if !self.0.seen.contains(&at(m).start) {
            self.0.arms(m, None);
        }
        visit::visit_expr_match(self, m);
    }

    fn visit_expr_if(&mut self, i: &'e syn::ExprIf) {
        self.0.is_kind(&i.cond, &i.then_branch);
        self.0.test(&i.cond, &i.then_branch);
        self.0.turned(i);
        visit::visit_expr_if(self, i);
    }

    fn visit_expr_while(&mut self, w: &'e syn::ExprWhile) {
        self.0.test(&w.cond, &w.body);
        visit::visit_expr_while(self, w);
    }

    fn visit_block(&mut self, b: &'e Block) {
        self.0.block(b);
    }

    fn visit_item(&mut self, _: &'e syn::Item) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(body: &str) -> String {
        let text = format!(
            "struct Car {{\nengine: Option<Engine>,\nway: i32,\n}}\n\nimpl Car {{\nfn stop(&mut self) {{\n}}\n\n\
             fn run(&mut self, gear: i32) {{\n{body}}}\n}}\n"
        );
        let new = outright(&text, &HashSet::new()).unwrap_or(text);
        let new = unmarked(&new);
        let (_, body) = new.split_once("gear: i32) {\n").expect("the function is there");
        body.strip_suffix("}\n}\n").expect("it ends").to_string()
    }

    #[test]
    fn what_is_taken_out_again_and_again_has_a_name() {
        let code = "self.way += self.engine.as_ref().unwrap().power * gear;\n\
                    self.engine.as_mut().unwrap().heat += 1;\n";
        let expected = "let engine = self.engine.as_mut().unwrap();\n\
                        self.way += engine.power * gear;\nengine.heat += 1;\n";
        assert_eq!(new(code), expected);
        // What the car does in between could be to its engine.
        let code = code.replace(";\nself.engine", ";\nself.stop();\nself.engine");
        assert_eq!(new(&code), code);
    }

    #[test]
    fn a_test_gives_what_it_finds() {
        let code = "if self.engine.is_some() && gear > 0 {\nself.engine.as_mut().unwrap().heat += 1;\nself.stop();\n}\n";
        let expected =
            "if let Some(engine) = &mut self.engine && gear > 0 {\nengine.heat += 1;\nself.stop();\n}\n";
        assert_eq!(new(code), expected);
        let code =
            "if self.engine.is_none() {\nreturn;\n}\nself.way = self.engine.as_ref().unwrap().power;\n";
        let expected = "let Some(engine) = &self.engine else {\nreturn;\n};\nself.way = engine.power;\n";
        assert_eq!(new(code), expected);
        let code = "if self.engine.is_none() {\nself.way = 0;\n} else {\nself.way = self.engine.as_ref().unwrap().power;\n}\n";
        let expected =
            "if let Some(engine) = &self.engine {\nself.way = engine.power;\n} else {\nself.way = 0;\n}\n";
        assert_eq!(new(code), expected);
        let code = "if self.engine.is_some() {\nsell(self.engine.clone().unwrap());\n}\n";
        let expected = "if let Some(engine) = &self.engine {\nsell(engine.clone());\n}\n";
        assert_eq!(new(code), expected);
    }

    #[test]
    fn what_a_test_finds_is_copied_there() {
        let code = "if gear > 0 && self.engine.is_some() {\nself.drive(self.engine.clone().unwrap());\n}\n";
        let expected = "if gear > 0 && let Some(engine) = self.engine.clone() {\nself.drive(engine);\n}\n";
        assert_eq!(new(code), expected);
        // Not where the code has it several times.
        let code =
            "if self.engine.is_some() {\nfor _ in 0..gear {\nkeep(self.engine.clone().unwrap());\n}\n}\n";
        let expected =
            "if let Some(engine) = &self.engine {\nfor _ in 0..gear {\nkeep(engine.clone());\n}\n}\n";
        assert_eq!(new(code), expected);
    }

    #[test]
    fn one_of_several_tests_gives_what_it_finds() {
        let code = "if gear < 1 || self.engine.is_none() || self.way < self.engine.as_ref().unwrap().power {\nreturn;\n}\n\
                    self.way = self.engine.as_ref().unwrap().power;\n";
        let expected = "if gear < 1 {\nreturn;\n}\nlet Some(engine) = &self.engine else {\nreturn;\n};\n\
                        if self.way < engine.power {\nreturn;\n}\nself.way = engine.power;\n";
        assert_eq!(new(code), expected);
        let code = "if gear < 1 || self.engine.is_none() {\nreturn;\n}\nself.way = self.engine.as_ref().unwrap().power;\n";
        let expected = "if gear < 1 {\nreturn;\n}\nlet Some(engine) = &self.engine else {\nreturn;\n};\nself.way = engine.power;\n";
        assert_eq!(new(code), expected);
        // Not if what they do is long, or if nothing needs it.
        let long = code.replace("return;", "self.way = 1;\nself.gear = 1;\nself.heat += 1;\nreturn;");
        assert_eq!(new(&long), long);
        let code = "if gear < 1 || self.engine.is_none() {\nreturn;\n}\nself.way = 1;\n";
        assert_eq!(new(code), code);
    }

    #[test]
    fn a_kind_has_the_name_that_the_code_gives_it() {
        let kinds = "struct Thing {\nkind: Kind,\nx: i32,\n}\n\nimpl Thing {\n\
             fn wall(&self) -> &Wall {\nmatch &self.kind {\nKind::Wall(wall) => wall,\n_ => unreachable!(),\n}\n}\n\n\
             fn wall_mut(&mut self) -> &mut Wall {\nmatch &mut self.kind {\nKind::Wall(wall) => wall,\n_ => unreachable!(),\n}\n}\n}\n";
        let new = |body: &str| {
            let text = format!("{kinds}\nfn run(things: &mut Vec<Thing>, i: usize) {{\n{body}}}\n");
            let new = unmarked(&outright(&text, &HashSet::new()).unwrap_or(text));
            let (_, body) = new.split_once("i: usize) {\n").expect("the function is there");
            body.strip_suffix("}\n").expect("it ends").to_string()
        };
        let code = "match things[i].kind {\nKind::Wall(_) => {\nthings[i].wall_mut().cracks += 1;\n\
                    things[i].x += things[i].wall().cracks;\nthings.pop();\nthings[i].wall_mut().cracks = 0;\n}\n_ => things.clear(),\n}\n";
        let expected = "match &mut things[i].kind {\nKind::Wall(wall) => {\nwall.cracks += 1;\n\
                        things[i].x += wall.cracks;\nthings.pop();\nthings[i].wall_mut().cracks = 0;\n}\n_ => things.clear(),\n}\n";
        assert_eq!(new(code), expected);
        let code = "if matches!(things[i].kind, Kind::Wall(_)) && i > 0 {\nprintln!(\"{}\", things[i].wall().cracks);\n}\n";
        let expected =
            "if let Kind::Wall(wall) = &things[i].kind && i > 0 {\nprintln!(\"{}\", wall.cracks);\n}\n";
        assert_eq!(new(code), expected);
        let code = "things[i].wall_mut().cracks += 1;\nthings[i].wall_mut().seen = true;\nthings[i].x = 0;\n";
        let expected =
            "let wall = things[i].wall_mut();\nwall.cracks += 1;\nwall.seen = true;\nthings[i].x = 0;\n";
        assert_eq!(new(code), expected);
        let code = "if i > 0 {\nthings[i].wall_mut().cracks += 1;\n}\n";
        assert_eq!(new(code), code);
        let code = "match things[i].kind {\nKind::Wall(_) => {\nlet thing = &mut things[i];\n\
                    thing.wall_mut().cracks += 1;\nthing.x = 0;\n}\n_ => things.clear(),\n}\n";
        let expected = "let thing = &mut things[i];\nmatch &mut thing.kind {\nKind::Wall(wall) => {\n\
                        wall.cracks += 1;\nthing.x = 0;\n}\n_ => things.clear(),\n}\n";
        assert_eq!(new(code), expected);
        // The name is somebody else's after that.
        let more = format!("{code}thing.x = 1;\n");
        assert!(new(&more).starts_with("match things[i].kind"));
    }

    #[test]
    fn what_was_there_only_to_find_out_goes() {
        let code = "self.engine.as_ref().unwrap();\nself.way += self.engine.as_ref().unwrap().power;\n";
        let expected = "let engine = self.engine.as_ref().unwrap();\nself.way += engine.power;\n";
        assert_eq!(new(code), expected);
    }

    #[test]
    fn a_change_later_in_a_loop_is_one_before() {
        let code = "for i in 0..gear {\nself.way += self.engine.as_ref().unwrap().power;\nself.stop();\n}\n\
                    self.way += self.engine.as_ref().unwrap().power;\n";
        assert_eq!(new(code), code);
    }
}
