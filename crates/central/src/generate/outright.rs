//! What is there gets a name. Where code tests whether something is there and then takes it out each
//! time that it needs it, the test does both, `if let Some(engine) = &mut self.engine`, and where it
//! takes the same thing out again and again, it does so once: `let engine = self.engine.as_mut().unwrap();`.

use super::edits::{At, Edits, at};
use super::syntax::{all_functions, arguments, is_assignment, names_in};
use hashbrown::{HashMap, HashSet};
use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Stmt};

/// Library methods that change what they are called on.
const CHANGING: &str = " push push_back push_front push_str pop pop_back pop_front insert remove \
    swap_remove clear retain retain_mut sort sort_by sort_by_key sort_unstable sort_unstable_by \
    extend extend_from_slice truncate drain swap reverse resize resize_with entry iter_mut get_mut \
    as_mut as_deref_mut take replace append dedup fill split_off split_at_mut values_mut last_mut \
    first_mut chunks_mut get_or_insert_with rotate_left rotate_right copy_from_slice next next_back \
    write_str write_fmt write_all flush read_line insert_mut or_insert ";

/// The program with names for what is there. Those at the places in `refused` are left alone. Each
/// begins and ends with a mark, by which [`refuses`] finds it again.
pub fn outright(text: &str, refused: &HashSet<usize>) -> Option<String> {
    let file = syn::parse_file(text).ok()?;
    let mut changing = Changing::default();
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
        given: HashMap::new(),
        done: HashSet::new(),
        found: false,
    };
    for (_, _, sig, block) in all_functions(&file) {
        if !text[at(block)].contains("unwrap()") {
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
fn marks(key: usize) -> (String, String) {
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
}

/// How code takes out what is there.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Way {
    /// `x.unwrap()`: a copy, or the thing itself.
    Out,
    /// `x.as_ref().unwrap()`
    Lent,
    /// `x.as_deref().unwrap()`
    Deref,
}

struct Use<'t> {
    /// The place, as it is written, and the way.
    of: (String, Way),
    place: Place<'t>,
    changes: bool,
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
    fn of(text: &'a str, e: &Expr) -> Option<Place<'a>> {
        let name = match e {
            Expr::Path(p) => p.path.get_ident()?.to_string(),
            Expr::Field(f) => match &f.member {
                syn::Member::Named(n) => n.to_string(),
                syn::Member::Unnamed(_) => return None,
            },
            _ => return None,
        };
        let mut depends = Vec::new();
        let (chain, _) = parts(e, &mut depends)?;
        Some(Place { text: &text[at(e)], chain, depends, name })
    }

    /// A local, or what the function is given.
    fn is_local(&self) -> bool {
        self.text == self.name
    }
}

/// The parts of a place, and whether more could follow.
fn parts(e: &Expr, depends: &mut Vec<Chain>) -> Option<(Chain, bool)> {
    match e {
        Expr::Path(p) => p.path.get_ident().map(|i| (vec![i.to_string()], true)),
        Expr::Field(f) => {
            let (mut chain, open) = parts(&f.base, depends)?;
            if open {
                chain.push(f.member.to_token_stream().to_string());
            }
            Some((chain, open))
        }
        Expr::Index(i) => {
            let (chain, _) = parts(&i.expr, depends)?;
            let index = if let Expr::Cast(c) = &*i.index { &c.expr } else { &i.index };
            if !matches!(&**index, Expr::Lit(_)) {
                let (index, _) = parts(index, depends)?;
                depends.push(index);
            }
            Some((chain, false))
        }
        _ => None,
    }
}

/// Whether one of the places is in the other.
fn meet(a: &[String], b: &[String]) -> bool {
    a.iter().zip(b).all(|(a, b)| a == b)
}

/// The place that a call takes out what is there from, the way, and whether to change it.
fn taken(e: &Expr) -> Option<(&Expr, Way, bool)> {
    let method =
        |e: &Expr, name: &str| matches!(e, Expr::MethodCall(c) if c.method == name && c.args.is_empty());
    let Expr::MethodCall(c) = e else { return None };
    if !method(e, "unwrap") {
        return None;
    }
    let ways = [
        ("as_ref", Way::Lent, false),
        ("as_mut", Way::Lent, true),
        ("as_deref", Way::Deref, false),
        ("as_deref_mut", Way::Deref, true),
    ];
    let way = ways.into_iter().find(|(name, ..)| method(&c.receiver, name));
    let (place, way, changes) = match (way, &*c.receiver) {
        (Some((_, way, changes)), Expr::MethodCall(inner)) => (&*inner.receiver, way, changes),
        _ => (&*c.receiver, Way::Out, false),
    };
    matches!(place, Expr::Path(_) | Expr::Field(_)).then_some((place, way, changes))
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
        if taken(e).is_some() {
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
        if let Some((place, way, changes)) = taken(e)
            && let Some(p) = Place::of(self.text, place)
        {
            let of = (p.text.split_whitespace().collect(), way);
            let within = self.within.clone();
            self.found.uses.push(Use { of, place: p, changes, all: at(e), sure: self.sure, within });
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
    /// The names in the function, and those that are given in it.
    words: HashSet<String>,
    given: HashMap<String, (String, Way)>,
    /// Where the uses start that have a name already.
    done: HashSet<usize>,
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
                && f.uses
                    .iter()
                    .all(|u| u.of == *of || fits(&u.place.chain, u.changes, u.all.start, &u.within))
        });
        all.then_some((uses.len(), changes))
    }

    /// The name for what is at the place.
    fn name(&mut self, place: &Place, of: &(String, Way)) -> Option<String> {
        if place.is_local() {
            return Some(place.name.clone());
        }
        let root = place.chain.first().filter(|r| *r != "self" && r.len() + place.name.len() < 24);
        let long = root.map(|r| format!("{r}_{}", place.name));
        for name in std::iter::once(place.name.clone()).chain(long) {
            match self.given.get(&name) {
                Some(other) if other != of => {}
                Some(_) => return Some(name),
                None if self.words.contains(&name) => {}
                None => {
                    self.given.insert(name.clone(), of.clone());
                    return Some(name);
                }
            }
        }
        None
    }

    /// Puts the name wherever the code takes out what is there.
    fn put(&mut self, code: &[Found], of: &(String, Way), name: &str) {
        for u in code.iter().flat_map(|f| &f.uses).filter(|u| u.of == *of) {
            if self.done.insert(u.all.start) {
                // `x.unwrap();` was there only to find out.
                let line = |c: char| c == '\n' || c == ' ';
                let alone = self.text[..u.all.start].trim_end_matches(' ').ends_with('\n')
                    && self.text[u.all.end..].starts_with(";\n");
                if alone && self.text[..u.all.start].trim_end_matches(line).ends_with([';', '{', '}']) {
                    self.edits.put(u.all.start..u.all.end + 2, "");
                } else {
                    self.edits.put(u.all.clone(), name);
                }
            }
        }
        self.found = true;
    }

    /// The names for a list of statements, and then those for what is in them.
    fn block(&mut self, b: &Block) {
        if !self.text[at(b)].contains("unwrap()") {
            return;
        }
        let code: Vec<Found> =
            b.stmts.iter().map(|s| Look::found(self.text, self.changing, |l| l.visit_stmt(s))).collect();
        for (i, s) in b.stmts.iter().enumerate() {
            self.leaves(b, i, s, &code);
        }
        let mut names: Vec<(usize, &Use)> = Vec::new();
        for (i, f) in code.iter().enumerate() {
            for u in f.uses.iter().filter(|u| u.sure) {
                names.push((i, u));
            }
        }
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
            let Some(name) = self.name(place, &u.of) else { continue };
            let (begins, ends) = marks(u.all.start);
            let how = match (u.of.1, changes) {
                (Way::Out, _) => "",
                (Way::Lent, false) => ".as_ref()",
                (Way::Lent, true) => ".as_mut()",
                (Way::Deref, false) => ".as_deref()",
                (Way::Deref, true) => ".as_deref_mut()",
            };
            let start = at(&b.stmts[i]).start;
            self.edits.put(start..start, format!("let {name} = {begins}{}{how}.unwrap();\n", place.text));
            let end = at(&b.stmts[j]).end;
            self.edits.put(end..end, ends);
            self.put(&code[i..=j], &u.of.clone(), &name);
        }
        for s in &b.stmts {
            Inside(self).visit_stmt(s);
        }
    }

    /// The name and the pattern for a test whether something is there, for the code after it: what
    /// goes after `let`.
    fn tested(&mut self, e: &Expr, code: &[Found], key: usize) -> Option<String> {
        if self.refused.contains(&key) {
            return None;
        }
        let place = Place::of(self.text, e)?;
        let text: String = place.text.split_whitespace().collect();
        let mut ways: Vec<Way> =
            code.iter().flat_map(|f| &f.uses).filter(|u| u.of.0 == text).map(|u| u.of.1).collect();
        ways.sort_unstable();
        ways.dedup();
        let [way] = ways[..] else { return None };
        let of = (text, way);
        let (_, changes) = self.fits(code, &place, &of)?;
        if place.is_local() && code.iter().any(|f| f.mentions(&place)) {
            return None;
        }
        let name = self.name(&place, &of)?;
        self.put(code, &of, &name);
        let (from, how) = match (way, changes) {
            (Way::Out, _) => ("", ""),
            (Way::Lent, false) => ("&", ""),
            (Way::Lent, true) => ("&mut ", ""),
            (Way::Deref, false) => ("", ".as_deref()"),
            (Way::Deref, true) => ("", ".as_deref_mut()"),
        };
        Some(format!("let Some({name}) = {}{from}{}{how}", marks(key).0, place.text))
    }

    /// `if engine.is_none() { return; }`, and what follows needs it: `let Some(engine) = engine else ..`
    fn leaves(&mut self, b: &Block, i: usize, s: &Stmt, code: &[Found]) {
        let Stmt::Expr(Expr::If(test), semi) = s else { return };
        let Some(e) = asks(&test.cond, "is_none") else { return };
        if test.else_branch.is_some() || !leaves(&test.then_branch) {
            return;
        }
        let text: String = self.text[at(e)].split_whitespace().collect();
        let ends: Vec<usize> =
            (i + 1..code.len()).rev().filter(|j| code[*j].uses.iter().any(|u| u.of.0 == text)).collect();
        for j in ends {
            // Where the last of them would not do, those before it can.
            let Some(head) = self.tested(e, &code[i + 1..=j], at(e).start) else { continue };
            let then = at(&test.then_branch);
            self.edits.put(at(test).start..then.start, format!("{head} else "));
            if semi.is_none() {
                self.edits.put(then.end..then.end, ";");
            }
            let end = at(&b.stmts[j]).end;
            self.edits.put(end..end, marks(at(e).start).1);
            return;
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

/// Finds the tests and the lists of statements in a statement.
struct Inside<'s, 'a, 't>(&'s mut Step<'a, 't>);

impl<'e> Visit<'e> for Inside<'_, '_, '_> {
    fn visit_expr_if(&mut self, i: &'e syn::ExprIf) {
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
