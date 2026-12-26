//! Which failures the program can tell. Java lets every method raise; Rust writes a failure into
//! the type of each function that has one. So only failures that something catches become
//! `Result`s, along the calls between the place that raises and the place that catches. All others
//! end the program where they happen.
//!
//! A failure of the machine (an index, a missing value, a division) can happen nearly anywhere.
//! Where a handler sees few places that have one, each of them tests and gives an `Err`. Where it
//! sees many, or one that a function value or a trait's method cannot hand on, they stay as they
//! are, and the handler catches the panic (`support/guard.rs`).

use crate::infer::{Facts, Shape, Ty};
use crate::ir::*;
use crate::missing::Known;
use crate::positions::Numbers as _;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};
use std::collections::{BTreeMap, BTreeSet};

/// A `finally` or a resource: it has to run whatever is raised.
pub const ANY: &str = "*";

/// How many places that can fail a handler sees at most for each of them to test for it.
const FEW: usize = 12;

/// How many methods a handler for all kinds of failures reaches at most to be there for those of the
/// machine too. One around more of the program is there for what the program raises itself.
const NEAR: usize = 40;

/// From how many places on a method that would end the program at each hands their failures on.
const PLACES: usize = 3;

type Set = BTreeSet<String>;

#[derive(Default)]
pub struct Failures {
    /// What is caught around some call of each method, the calls of its callers included.
    pub observed: HashMap<MethodKey, Set>,
    /// The methods that give a `Result`, under the name their whole family shares.
    pub fails: HashSet<MethodKey>,
    /// What each of them can fail with.
    pub thrown: HashMap<MethodKey, Set>,
    /// Of what nothing catches, what some of them give their callers all the same.
    pub handed: HashMap<MethodKey, Set>,
    /// The methods that test for the failures of the machine that something around them sees.
    pub tested: HashSet<MethodKey>,
    /// The methods that a handler for all kinds of failures is near.
    pub near: HashSet<MethodKey>,
    /// What can leave each method as a panic, of what something around it catches.
    pub panics: HashMap<MethodKey, Set>,
    /// The failures of the machine that something sees and that stay as they are.
    pub bare: Set,
    /// The expressions that fail in a way that something sees: each has to be written in a form
    /// that hands the failure on.
    pub seen: Vec<Seen>,
}

/// An operation whose failure a handler can see.
pub struct Seen {
    pub method: MethodKey,
    pub expr: u32,
    pub line: u32,
    pub class: String,
}

/// Whether an operation that can fail by a number is given one that is fine.
fn is_fine(op: &str, args: &[Expr]) -> bool {
    match op {
        "str.repeat" | "stream.limit" | "stream.skip" => counts(&args[1]),
        "list.copies" => counts(&args[0]),
        _ => false,
    }
}

/// Core's name of the failure that an operation raises when it cannot do its work.
pub fn raised_by(op: &str) -> Option<&'static str> {
    Some(match op {
        "int.parse" | "int.parse_radix" | "int.parse_unsigned" | "float.parse" | "big.parse" => "Number",
        "enum.value_of" | "uuid.parse" => "Argument",
        "regex.compile" => "Pattern",
        "json.parse" | "json.read" | "path.absolute" | "fs.read_text" | "fs.read_bytes" | "fs.read_lines"
        | "fs.write_text" | "fs.write_lines" | "fs.write_bytes" | "fs.append_text" | "fs.append_lines"
        | "fs.append_bytes" | "fs.create_dirs" | "fs.create_dir" | "fs.create_dir_all" | "fs.remove"
        | "fs.remove_any" | "fs.remove_there" | "fs.list" | "fs.entries" | "fs.size" | "fs.read_link"
        | "fs.is_same" | "fs.canonicalize" => "Io",
        "opt.get" | "opt.need" | "deque.pop_front" | "deque.pop_back" | "deque.first" | "deque.last"
        | "list.first" | "list.last" | "list.remove_first" | "list.remove_last" | "map.first_key"
        | "map.last_key" | "set.first" | "set.last" | "iter.next" | "list.max" | "list.min" => "Missing",
        "list.at" | "list.put" | "list.take_at" | "list.take_last" | "list.heap_pop" | "str.at" => "Index",
        "map.at" | "map.take" | "set.take_out" => "Key",
        "list.place_of" | "str.place_of" | "list.take_out" | "or_empty" | "float.in_domain" => "Argument",
        "math.floor_div" | "math.floor_mod" | "float.quotient" | "int.quotient" | "math.add_exact"
        | "math.mul_exact" | "big.exact_i32" | "big.exact_i64" | "math.sub_exact" | "math.neg_exact"
        | "math.abs_exact" | "math.narrow_exact" => "Arithmetic",
        "input.next_i32" | "input.next_f64" | "input.next_i64" => "Mismatch",
        "input.next_line" | "input.next_word" => "Missing",
        "iter.remove" | "iter.set" => "State",
        "rand.below" | "rand.between" | "str.repeat" | "list.copies" | "stream.limit" | "stream.skip"
        | "math.clamp" => "Argument",
        _ => return None,
    })
}

/// The failures of an operation that Rust has too, as a panic: an index, a division, a size, a
/// missing value.
pub fn panics(p: &Closed, f: &Facts, e: &Expr) -> Vec<&'static str> {
    let mut out = apart_from_null(e);
    if matches!(&e.kind, ExprKind::Index { index, .. } if f.within.contains(&index.id)) {
        out.clear();
    }
    if absent(p, f, e) {
        out.insert(0, "Null");
    }
    out
}

/// The same, whatever may be missing: what can be told before anything is known of the values.
pub fn apart_from_null(e: &Expr) -> Vec<&'static str> {
    let mut out = Vec::new();
    let zero = |r: &Expr| !matches!(r.kind, ExprKind::Int(n) if n != 0);
    match &e.kind {
        ExprKind::Index { .. } => out.push("ArrayIndex"),
        ExprKind::Binary { op: BinOp::Div | BinOp::Rem, l, r } if l.ty.is_int() && zero(r) => {
            out.push("Arithmetic")
        }
        ExprKind::Update { op: BinOp::Div | BinOp::Rem, value, at, .. } if at.is_int() && zero(value) => {
            out.push("Arithmetic")
        }
        ExprKind::NewArray(dims) if dims.iter().any(|d| !counts(d)) => out.push("Size"),
        ExprKind::Op(name, args) => match name.as_str() {
            "int.div_unsigned" | "int.rem_unsigned" if zero(&args[1]) => out.push("Arithmetic"),
            "list.get" | "list.set" | "list.remove_at" | "list.swap_remove" | "list.insert"
            | "list.insert_all" | "list.sub" => out.push("Index"),
            "str.char_at" | "str.sub" | "str.sub_from" | "str.from_range" => out.push("TextIndex"),
            "array.copy_of" if counts(&args[1]) => {}
            "array.copy_range" if args.len() > 3 => out.push("ArrayIndex"),
            "array.empty" if !counts(&args[0]) => out.push("Size"),
            "big.div" | "big.rem" | "big.mod" if !matches!(&args[1].kind, ExprKind::Op(of, n) if of == "big.of" && !zero(&n[0])) => {
                out.push("Arithmetic")
            }
            "math.floor_mod" | "math.floor_div" if e.ty.is_int() && zero(&args[1]) => out.push("Arithmetic"),
            _ => out.extend(ranges(name)),
        },
        _ => {}
    }
    out
}

/// Whether a number is made of lengths, so that it is a size.
fn counts(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Int(n) => *n >= 0,
        ExprKind::Op(name, _) => matches!(name.as_str(), "len" | "array.len" | "str.len"),
        ExprKind::Binary { op: BinOp::Add | BinOp::Mul | BinOp::Shr, l, r } => counts(l) && counts(r),
        _ => false,
    }
}

/// The failures of an operation on a part of an array, a list or a text that may not be there.
pub fn ranges(op: &str) -> &'static [&'static str] {
    match op {
        "list.sub" => &["Index", "Argument"],
        "array.fill_range"
        | "array.sort_range"
        | "array.sort_range_by"
        | "array.copy_range"
        | "list.binary_search_range" => &["ArrayIndex", "Argument"],
        "array.copy" => &["ArrayIndex"],
        "array.copy_of" => &["Size"],
        "sb.insert" | "sb.delete_at" | "sb.delete" | "sb.replace" | "sb.set_char" => &["TextIndex"],
        "sb.set_len" | "sb.push_range" | "str.from_range" => &["TextIndex"],
        "list.swap" => &["Index"],
        _ => &[],
    }
}

/// Whether the place is reached through something that can be missing.
pub fn reaches(p: &Closed, f: &Facts, place: &Expr) -> bool {
    matches!(&place.kind, ExprKind::Field { obj, .. } if absent(p, f, obj) || reaches(p, f, obj))
}

/// Whether the program needs a value where it can be missing.
pub fn absent(p: &Closed, f: &Facts, e: &Expr) -> bool {
    p.needed.contains(&e.id)
        && !f.narrowed.contains(&e.id)
        && f.exprs[e.id as usize].is_some_and(|t| f.null(t))
}

/// The methods that Rust calls by a trait of its own, which give no `Result`.
fn rigid(k: &MethodKey) -> bool {
    ASKED.contains(&k.1.as_str())
}

/// Stands for the function values that the program keeps or hands on: any call of one can run any.
pub fn functions() -> MethodKey {
    (String::new(), "a function value".into())
}

/// Stands for the functions of one kind that only the program itself calls: what they fail with is a
/// value that they give, as that of any other function is.
pub fn functions_of(node: u32) -> MethodKey {
    (String::new(), format!("the function values {node}"))
}

/// The kinds of functions, by their nodes, that only the program itself calls: no operation of the
/// library runs one, or makes one of others.
pub fn called(p: &Closed, f: &Facts) -> HashSet<u32> {
    let kind = |e: &Expr| {
        let t = f.exprs.get(e.id as usize).copied().flatten()?;
        (*f.shape(t) == Shape::Fn).then(|| f.root(t.node))
    };
    fn holds(f: &Facts, t: Ty, node: u32, depth: u32) -> bool {
        f.root(t.node) == node || depth < 4 && f.node(t).args.iter().any(|a| holds(f, *a, node, depth + 1))
    }
    let (mut all, mut run) = (HashSet::new(), HashSet::new());
    let mut look = |e: &Expr| {
        if matches!(e.kind, ExprKind::Lambda { .. }) {
            all.extend(kind(e));
        }
        let ExprKind::Op(name, args) = &e.kind else { return };
        if name != "needed" && (!keeps(name) || name.starts_with("cmp.")) {
            run.extend(args.iter().filter_map(kind));
        }
        // One that comes out of a container is one that the program put there.
        if let Some(node) = kind(e)
            && !args.iter().filter_map(|a| f.exprs[a.id as usize]).any(|t| holds(f, t, node, 0))
        {
            run.insert(node);
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut look, &mut |_| {});
    }
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut look, &mut |_| {}));
    all.retain(|n| !run.contains(n));
    all
}

/// The indices, by their ids, that are in the array for sure: a number, and a local that is one array
/// of a length that the program says, `int[] count = {0}`.
pub fn within(p: &Closed) -> HashSet<ExprId> {
    let mut out = HashSet::new();
    for m in p.methods.values() {
        let body = m.body.as_deref().unwrap_or_default();
        let mut lengths: HashMap<&str, i64> = HashMap::new();
        walk(body, &mut |_| {}, &mut |s| {
            let StmtKind::Let { name, init: Some(e), .. } = &s.kind else { return };
            let length = match &e.kind {
                ExprKind::Items(items) => items.len() as i64,
                ExprKind::NewArray(dims) => match dims.first().map(|d| &d.kind) {
                    Some(ExprKind::Int(n)) => *n,
                    _ => return,
                },
                _ => return,
            };
            lengths.insert(name, length);
        });
        if lengths.is_empty() {
            continue;
        }
        let mut look = |e: &Expr| {
            let ExprKind::Index { array, index } = &e.kind else { return };
            let array = match &array.kind {
                ExprKind::Op(name, args) if name == "needed" => &args[0],
                _ => array,
            };
            if let (ExprKind::Local(n), ExprKind::Int(at)) = (&array.kind, &index.kind)
                && lengths.get(n.as_str()).is_some_and(|length| (0..*length).contains(at))
                && !crate::specialize::assigns(body, n)
            {
                out.insert(index.id);
            }
        };
        walk(body, &mut look, &mut |_| {});
    }
    out
}

/// What raises a failure.
#[derive(Clone, Copy, PartialEq, Eq)]
enum By {
    /// The program, or an operation that says so.
    Program,
    /// The machine: Rust has it as a panic.
    Machine,
    /// A cast. It is tested where something sees it fail, and ends the program elsewhere.
    Cast,
}

/// A place that raises.
struct Site {
    method: MethodKey,
    /// The expression, and its line.
    at: (u32, u32),
    class: String,
    by: By,
    /// What is caught around it.
    around: Set,
    function: bool,
}

struct Call {
    from: MethodKey,
    to: MethodKey,
    /// The expression.
    at: u32,
    around: Set,
    /// Of that the part inside of the function value that the call is in.
    near: Set,
    function: bool,
}

/// A `try`, with what can reach it: its failures of the machine, and the methods that it calls.
struct Handler {
    method: MethodKey,
    catches: Set,
    sites: Vec<(String, bool)>,
    /// Whether it sees a cast that fails.
    casts: bool,
    calls: Vec<MethodKey>,
}

pub struct Program<'a> {
    pub p: &'a Closed,
    pub f: &'a Facts,
    pub group: &'a dyn Fn(&MethodKey) -> MethodKey,
}

/// The methods by numbers: what goes along the calls takes them many times.
#[derive(Default)]
struct Numbers<'a> {
    names: Vec<MethodKey>,
    ids: HashMap<MethodKey, usize>,
    /// Those of the groups that methods are in.
    groups: HashMap<&'a MethodKey, usize>,
}

impl<'a> Numbers<'a> {
    fn of(&mut self, k: MethodKey) -> usize {
        *self.ids.entry(k).or_insert_with_key(|k| {
            self.names.push(k.clone());
            self.names.len() - 1
        })
    }

    fn group(&mut self, it: &Program, k: &'a MethodKey) -> usize {
        if let Some(n) = self.groups.get(k) {
            return *n;
        }
        let n = self.of((it.group)(k));
        self.groups.insert(k, n);
        n
    }
}

/// The calls between two groups of methods that have the same catches around them.
#[derive(PartialEq, Eq, Hash)]
struct Edge<'a> {
    from: usize,
    to: usize,
    around: &'a Set,
    near: &'a Set,
    function: bool,
}

pub fn find(it: &Program) -> Failures {
    let p = it.p;
    let mut v = Visit::new(it, MethodKey::default());
    for (k, m) in &p.methods {
        v.method = k.clone();
        v.stmts(m.body.as_deref().unwrap_or_default());
    }
    let Visit { sites, calls, handlers, .. } = v;
    let mut numbers = Numbers::default();
    let edges: HashSet<Edge> = calls
        .iter()
        .map(|c| Edge {
            from: numbers.group(it, &c.from),
            to: numbers.of(c.to.clone()),
            around: &c.around,
            near: &c.near,
            function: c.function,
        })
        .collect();
    let at: Vec<usize> = sites.iter().map(|s| numbers.group(it, &s.method)).collect();
    let handled: Vec<Vec<usize>> =
        handlers.iter().map(|h| h.calls.iter().map(|k| numbers.of(k.clone())).collect()).collect();
    let Numbers { names, .. } = numbers;
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); names.len()];
    let mut before: Vec<Vec<&Edge>> = names.iter().map(|_| Vec::new()).collect();
    for e in &edges {
        after[e.from].push(e.to);
        before[e.to].push(e);
    }
    for to in &mut after {
        to.sort_unstable();
        to.dedup();
    }
    let mut out = Failures { observed: observed(&names, &edges, &after), ..Failures::default() };
    (out.tested, out.near) = tested(p, &names, &after, (&sites, &at), (&handlers, &handled));
    let nothing = Set::new();
    // What is caught around the calls of the method that the site is in, and with that around itself.
    let outside = |i: usize| out.observed.get(&names[at[i]]).unwrap_or(&nothing);
    let all = |i: usize| -> Set { sites[i].around.union(outside(i)).cloned().collect() };
    let mut bare = Set::new();
    for (i, s) in sites.iter().enumerate().filter(|(_, s)| s.by == By::Machine) {
        let from = &names[at[i]];
        if !out.tested.contains(from) && !bare.contains(&s.class) && out.sees(p, from, &s.class, &all(i)) {
            bare.insert(s.class.clone());
        }
    }
    let mut seen = Vec::new();
    for (i, s) in sites.iter().enumerate().filter(|(_, s)| s.at.0 != 0) {
        if meant(p, &s.class, &s.around) || meant(p, &s.class, outside(i)) {
            let (expr, line) = s.at;
            seen.push(Seen { method: s.method.clone(), expr, line, class: s.class.clone() });
        }
    }
    // What makes a failure gives that one, whatever else goes wrong in it.
    let rigid = |k: &MethodKey| {
        rigid(k)
            || p.methods.get(k).is_some_and(|m| m.kind == MethodKind::Ctor)
                && p.classes.get(&k.0).is_some_and(|c| c.kind == ClassKind::Exception)
    };
    let mut work: Vec<(bool, usize, &str)> = Vec::new();
    for (i, s) in sites.iter().enumerate() {
        let from = &names[at[i]];
        let tested = s.by == By::Program || out.tested.contains(from);
        // One that nobody is there for ends the program where it happens.
        let lost = s.by != By::Program && !out.takes(p, from, &s.class, outside(i));
        let tested = tested || s.by == By::Cast;
        if !lost && !caught(p, &s.class, &s.around) {
            work.push((tested && !s.function && !rigid(from), at[i], &s.class));
        }
    }
    let mut leaves: HashSet<(bool, usize, &str)> = HashSet::new();
    while let Some(it @ (value, m, class)) = work.pop() {
        let around = out.observed.get(&names[m]);
        if leaves.contains(&it) || !around.is_some_and(|o| observes(p, class, o)) {
            continue;
        }
        leaves.insert(it);
        for e in &before[m] {
            if !caught(p, class, e.near) && !caught(p, class, e.around) {
                work.push((value && !e.function && !rigid(&names[e.from]), e.from, class));
            }
        }
    }
    for (value, m, class) in leaves {
        let set = if value { &mut out.thrown } else { &mut out.panics };
        set.entry(names[m].clone()).or_default().insert(class.to_string());
    }
    (out.bare, out.seen) = (bare, seen);
    hand_on(it, &mut out, (&sites, &calls, &handlers));
    out.fails = out.thrown.keys().cloned().collect();
    out
}

/// A method that reads a row has a failure for each field of the row, and the program ends at each if
/// nothing catches it. Where there are several such places, and fewer that call the method, it gives the
/// failure to those.
fn hand_on(it: &Program, out: &mut Failures, (sites, calls, handlers): (&[Site], &[Call], &[Handler])) {
    let p = it.p;
    let mut members: HashMap<MethodKey, usize> = HashMap::new();
    p.methods.keys().for_each(|k| *members.entry((it.group)(k)).or_default() += 1);
    let fits =
        |k: &MethodKey| p.methods.contains_key(k) && *k != p.entry && !rigid(k) && members.get(k) == Some(&1);
    let with_handlers: HashSet<&MethodKey> = handlers.iter().map(|h| &h.method).collect();
    // The places that call a method that can fail, by the method that they are in.
    let mut places: BTreeMap<MethodKey, Vec<&Call>> = BTreeMap::new();
    let mut callers: HashMap<&MethodKey, Vec<(MethodKey, &Call)>> = HashMap::new();
    for c in calls {
        let from = (it.group)(&c.from);
        callers.entry(&c.to).or_default().push((from.clone(), c));
        if !c.function && c.around.is_empty() {
            places.entry(from).or_default().push(c);
        }
    }
    places.retain(|k, all| all.len() >= PLACES && fits(k) && !with_handlers.contains(k));
    let count = |all: &mut dyn Iterator<Item = &Call>| all.map(|c| c.at).collect::<HashSet<_>>().len();
    loop {
        let mut more: Vec<(MethodKey, Set)> = Vec::new();
        for (k, all) in places.iter().filter(|(k, _)| !out.thrown.contains_key(*k)) {
            let ends = |c: &&Call| out.thrown.contains_key(&c.to);
            let failing = count(&mut all.iter().copied().filter(ends));
            let ends_here = |(from, c): &(MethodKey, &Call)| c.function || !out.handed.contains_key(from);
            let called = callers.get(k).map_or(0, |all| {
                count(&mut all.iter().filter(|c| c.0 != *k && ends_here(c)).map(|(_, c)| *c))
            });
            if failing >= PLACES && failing > called {
                let classes = all.iter().filter_map(|c| out.thrown.get(&c.to)).flatten().cloned();
                more.push((k.clone(), classes.collect()));
            }
        }
        if more.is_empty() {
            return;
        }
        for (k, mut classes) in more {
            let own = sites.iter().filter(|s| s.by == By::Program && !s.function && s.method == k);
            let own: Set = own.map(|s| s.class.clone()).filter(|c| observes(p, c, &classes)).collect();
            out.handed.insert(k.clone(), classes.clone());
            classes.extend(own);
            out.thrown.insert(k, classes);
        }
    }
}

/// What is caught around some call of each method, the calls of its callers included.
fn observed(names: &[MethodKey], edges: &HashSet<Edge>, after: &[Vec<usize>]) -> HashMap<MethodKey, Set> {
    let mut found: Vec<Option<BTreeSet<&str>>> = vec![None; names.len()];
    let mut work: Vec<(usize, &str)> = Vec::new();
    for e in edges {
        let known = found[e.to].get_or_insert_default();
        work.extend(e.around.iter().filter(|c| known.insert(c)).map(|c| (e.to, c.as_str())));
    }
    while let Some((at, class)) = work.pop() {
        for to in &after[at] {
            if found[*to].get_or_insert_default().insert(class) {
                work.push((*to, class));
            }
        }
    }
    let owned = |set: BTreeSet<&str>| set.into_iter().map(str::to_string).collect();
    let named = names.iter().zip(found);
    named.filter_map(|(k, set)| Some((k.clone(), owned(set?)))).collect()
}

/// What a cast says that fails.
pub const OTHER_CLASS: &str = "an object of another class";

/// Whether it is the failure of a cast, whose test stands before the cast itself.
pub fn of_cast(thrown: &Expr) -> bool {
    matches!(&thrown.kind, ExprKind::New { ctor, args } if ctor == "library"
        && matches!(&args[..], [Expr { kind: ExprKind::Str(s), .. }] if s == OTHER_CLASS))
}

/// The program without the tests before a value is taken out of a family of unlike values, where
/// nobody sees which failure it is: it fails there, too, if it is of another kind.
pub fn without_tests(p: &Closed, f: &Facts) -> Option<Closed> {
    let of_family = |c: &str| p.classes.get(c).is_some_and(|c| c.source.is_some());
    let test = |s: &Stmt| -> bool {
        let StmtKind::If { c, t, e } = &s.kind else { return false };
        let [Stmt { kind: StmtKind::Throw(thrown), .. }] = &t[..] else { return false };
        let mut found = false;
        walk_expr(
            c,
            &mut |e| {
                if let ExprKind::Is { class: Type::Class(c, _), .. } = &e.kind {
                    found |= of_family(c) && p.supers(c).all(of_family);
                }
            },
            &mut |_| {},
        );
        e.is_empty() && of_cast(thrown) && found
    };
    let has = |m: &Method| {
        let found = std::cell::Cell::new(false);
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            found.set(found.get() || test(s));
        });
        found.get()
    };
    let with: Vec<&MethodKey> = p.methods.iter().filter(|(_, m)| has(m)).map(|(k, _)| k).collect();
    if with.is_empty() {
        return None;
    }
    let class = p.failures.get("Cast")?;
    let known = find(&Program { p, f, group: &|k| k.clone() });
    let sees = |k: &MethodKey| known.observed.get(k).is_some_and(|o| known.takes(p, k, class, o));
    let mut out = p.clone();
    let mut changed = false;
    for k in with.into_iter().filter(|k| !sees(k) && !sees(&functions())) {
        let body = out.methods.get_mut(k).and_then(|m| m.body.as_mut())?;
        let mut inside = false;
        walk(body, &mut |_| {}, &mut |s| {
            if let StmtKind::Try { catches, last, .. } = &s.kind {
                let all = catches.iter().flat_map(|c| &c.classes);
                inside |=
                    !last.is_empty() || all.into_iter().any(|c| p.extends(class, c) || p.extends(c, class));
            }
        });
        if inside {
            continue;
        }
        let mut drop = |body: &mut Vec<Stmt>| body.retain(|s| !test(s));
        drop(body);
        bodies(body, &mut drop);
        changed = true;
    }
    changed.then_some(out)
}

/// Takes away the handlers for what nothing in the program raises: an `ArrayStoreException` where every
/// array holds what its type says.
pub fn without_idle(p: &mut Closed) {
    let raised: Vec<String> = p.created.iter().chain(p.failures.values()).cloned().collect();
    let mut idle: HashSet<String> = HashSet::new();
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            if let StmtKind::Try { catches, .. } = &s.kind {
                idle.extend(catches.iter().flat_map(|c| &c.classes).cloned());
            }
        });
    }
    // The machine raises errors by itself: when there is no room left for calls, or in memory.
    idle.retain(|c| !c.ends_with("Error") && c != ANY && !raised.iter().any(|r| r == c || p.extends(r, c)));
    if idle.is_empty() {
        return;
    }
    let mut drop = |body: &mut Vec<Stmt>| {
        for s in body {
            let StmtKind::Try { resources, body, catches, last } = &mut s.kind else { continue };
            catches.iter_mut().for_each(|c| c.classes.retain(|c| !idle.contains(c)));
            catches.retain(|c| !c.classes.is_empty());
            if resources.is_empty() && catches.is_empty() && last.is_empty() {
                s.kind = StmtKind::Block(std::mem::take(body));
            }
        }
    };
    for body in p.methods.values_mut().filter_map(|m| m.body.as_mut()) {
        bodies(body, &mut drop);
        drop(body);
    }
}

/// Every list of statements in these.
fn bodies(body: &mut Vec<Stmt>, f: &mut dyn FnMut(&mut Vec<Stmt>)) {
    for s in body {
        let mut each = |b: &mut Vec<Stmt>| {
            f(b);
            bodies(b, f);
        };
        own_bodies(s, &mut each);
        inner_bodies(s, &mut each);
    }
}

/// The methods whose failures of the machine become values: those that a handler sees where it
/// sees few of them. And those that a handler is near. `after`: what each method calls. The sites
/// come with the methods that they are in, and the handlers with those that they call.
fn tested(
    p: &Closed,
    names: &[MethodKey],
    after: &[Vec<usize>],
    (sites, at): (&[Site], &[usize]),
    (handlers, handled): (&[Handler], &[Vec<usize>]),
) -> (HashSet<MethodKey>, HashSet<MethodKey>) {
    // How often each method can fail in each way, by the machine.
    let mut own: Vec<BTreeMap<&str, usize>> = vec![BTreeMap::new(); names.len()];
    for (s, m) in sites.iter().zip(at).filter(|(s, _)| s.by == By::Machine && !s.function) {
        *own[*m].entry(&s.class).or_default() += 1;
    }
    let mut casts = vec![false; names.len()];
    sites.iter().zip(at).filter(|(s, _)| s.by == By::Cast).for_each(|(_, m)| casts[*m] = true);
    let cast = p.failures.get("Cast");
    let (mut out, mut near) = (HashSet::new(), HashSet::new());
    for (h, calls) in handlers.iter().zip(handled) {
        let mut known: HashMap<&str, bool> = HashMap::new();
        let mut stuck = false;
        let mut count = 0;
        for (class, function) in &h.sites {
            if *known.entry(class).or_insert_with(|| observes(p, class, &h.catches)) {
                count += 1;
                stuck |= *function;
            }
        }
        let mut with = Vec::new();
        if count > 0 {
            with.push(&h.method);
        }
        let casting = cast.is_some_and(|c| observes(p, c, &h.catches));
        let mut with_casts = Vec::new();
        if casting && h.casts {
            with_casts.push(&h.method);
        }
        let mut seen: HashSet<usize> = calls.iter().copied().collect();
        let mut work: Vec<usize> = calls.clone();
        while let Some(m) = work.pop() {
            let mine: usize = own[m]
                .iter()
                .filter(|(class, _)| *known.entry(class).or_insert_with(|| observes(p, class, &h.catches)))
                .map(|(_, n)| n)
                .sum();
            if mine > 0 {
                count += mine;
                stuck |= rigid(&names[m]);
                with.push(&names[m]);
            }
            if casting && casts[m] {
                with_casts.push(&names[m]);
            }
            if seen.len() > NEAR && (stuck || count > FEW) {
                break;
            }
            work.extend(after[m].iter().filter(|m| seen.insert(**m)));
        }
        if seen.len() <= NEAR {
            near.extend(with.iter().chain(&with_casts).map(|k| (*k).clone()));
        }
        if !stuck && count <= FEW {
            out.extend(with.into_iter().cloned());
        }
    }
    (out, near)
}

impl Failures {
    /// Whether something around the method takes a failure of the machine that stays a panic.
    pub fn sees(&self, p: &Closed, method: &MethodKey, class: &str, around: &Set) -> bool {
        if self.near.contains(method) { observes(p, class, around) } else { meant(p, class, around) }
    }

    /// Whether the method gives a failure of the class to its callers, although nothing catches it.
    pub fn hands_on(&self, p: &Closed, method: &MethodKey, class: &str) -> bool {
        self.handed.get(method).is_some_and(|h| observes(p, class, h))
    }

    /// Whether something around the method takes a failure of the machine or of a cast.
    pub fn takes(&self, p: &Closed, method: &MethodKey, class: &str, around: &Set) -> bool {
        self.tested.contains(method) && observes(p, class, around) || self.sees(p, method, class, around)
    }
}

/// The failures that leave `body` as values, and those that leave it as panics, of those that
/// something `around` it sees.
pub fn leaving(
    it: &Program,
    known: &Failures,
    method: &MethodKey,
    body: &[Stmt],
    around: &Set,
) -> (Set, Set) {
    let mut v = Visit::new(it, method.clone());
    v.stmts(body);
    let tested = known.tested.contains(&(it.group)(method));
    let (mut values, mut panics) = (Set::new(), Set::new());
    for s in v.sites.iter().filter(|s| s.method == *method && !caught(it.p, &s.class, &s.around)) {
        let sees = match s.by != By::Program && !tested {
            true => known.sees(it.p, &(it.group)(method), &s.class, around),
            false => observes(it.p, &s.class, around),
        };
        if !sees {
            continue;
        }
        let value = (s.by != By::Machine || tested) && !s.function;
        if value { &mut values } else { &mut panics }.insert(s.class.clone());
    }
    for c in v.calls.iter().filter(|c| c.from == *method) {
        for (value, set) in [(true, &known.thrown), (false, &known.panics)] {
            let Some(set) = set.get(&c.to) else { continue };
            // The program ends there if nothing sees any of them.
            if value && !set.iter().any(|k| observes(it.p, k, around)) {
                continue;
            }
            for class in set.iter().filter(|k| !caught(it.p, k, &c.around)) {
                if value && !c.function { &mut values } else { &mut panics }.insert(class.clone());
            }
        }
    }
    (values, panics)
}

/// Whether one of the catches takes every failure of the class.
pub fn caught(p: &Closed, class: &str, around: &Set) -> bool {
    around.iter().any(|k| k != ANY && p.extends(class, k))
}

/// Whether one of the catches can take a failure of the class.
pub fn observes(p: &Closed, class: &str, around: &Set) -> bool {
    around.iter().any(|k| k == ANY || p.extends(class, k) || p.extends(k, class))
}

/// Whether one of the catches is there for failures of the class. One for all kinds of failures is
/// there for what the program raises: a missing value that ends up in it is a mistake, which may as
/// well end the program.
pub fn meant(p: &Closed, class: &str, around: &Set) -> bool {
    let machine = ["Null", "Cast", "Arithmetic", "Index"];
    let all = |k: &str| machine.iter().all(|m| p.failures.get(*m).is_none_or(|f| p.extends(f, k)));
    around.iter().any(|k| k != ANY && !all(k) && (p.extends(class, k) || p.extends(k, class)))
}

/// The failures of the machine.
const MACHINE: [&str; 7] = ["ArrayIndex", "Index", "TextIndex", "Arithmetic", "Null", "Cast", "Size"];

/// The failures of the machine that something in the program catches: a handler that is there for
/// them, or one for all kinds of failures near a place that can have one.
pub fn of_machine(p: &Closed) -> BTreeSet<&'static str> {
    if p.methods.len() > crate::MANY {
        return p.machine.get_or_init(|| seen(p)).clone();
    }
    seen(p)
}

fn seen(p: &Closed) -> BTreeSet<&'static str> {
    let mut out: BTreeSet<&'static str> =
        MACHINE.into_iter().filter(|k| !p.failures.contains_key(*k)).collect();
    let mut functions: Option<Reach> = None;
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut |_| {}, &mut |s| {
            let StmtKind::Try { resources, body, catches, last } = &s.kind else { return };
            let mut around: Set = catches.iter().flat_map(|c| c.classes.iter().cloned()).collect();
            // A resource is closed all the same: the program ends.
            if shows(p, last) {
                around.insert(ANY.to_string());
            }
            let class = |k: &str| p.failures.get(k).map_or("", String::as_str);
            out.extend(MACHINE.into_iter().filter(|k| meant(p, class(k), &around)));
            let left: Vec<&'static str> =
                MACHINE.into_iter().filter(|k| !out.contains(*k) && observes(p, class(k), &around)).collect();
            if left.is_empty() {
                return;
            }
            let mut reach = Reach::default();
            reach.stmts(p, body);
            for r in resources {
                reach.expr(&r.init);
            }
            reach.settle(p);
            if reach.unknown {
                reach.join(functions.get_or_insert_with(|| Reach::functions(p)));
            }
            if reach.methods.len() <= NEAR {
                out.extend(left.into_iter().filter(|k| reach.kinds.contains(k)));
            }
        });
    }
    out
}

/// What running some statements can come to.
#[derive(Default)]
struct Reach {
    methods: HashSet<MethodKey>,
    work: Vec<MethodKey>,
    kinds: BTreeSet<&'static str>,
    /// It runs a function value.
    unknown: bool,
}

impl Reach {
    fn stmts(&mut self, p: &Closed, body: &[Stmt]) {
        walk(body, &mut |e| self.expr(e), &mut |_| {});
        walk(
            body,
            &mut |e| {
                if p.needed.contains(&e.id) {
                    self.kinds.insert("Null");
                }
            },
            &mut |_| {},
        );
        for k in crate::touches::direct_calls(p, body) {
            if self.methods.insert(k.clone()) {
                self.work.push(k);
            }
        }
    }

    /// What the expression itself does.
    fn expr(&mut self, e: &Expr) {
        self.kinds.extend(apart_from_null(e));
        match &e.kind {
            ExprKind::Cast(_) if matches!(e.ty, Type::Class(..)) => {
                self.kinds.insert("Cast");
            }
            ExprKind::Op(name, _) => self.unknown |= name == "call",
            _ => {}
        }
    }

    /// Follows the calls, as long as they are few.
    fn settle(&mut self, p: &Closed) {
        while let Some(k) = self.work.pop() {
            if self.methods.len() > NEAR {
                return;
            }
            if k == crate::touches::unsaid() {
                for u in p.unsaid() {
                    if self.methods.insert(u.clone()) {
                        self.work.push(u.clone());
                    }
                }
            } else if let Some(body) = p.methods.get(&k).and_then(|m| m.body.as_deref()) {
                self.stmts(p, body);
            }
        }
    }

    /// The same for all the function values of the program.
    fn functions(p: &Closed) -> Reach {
        let mut out = Reach::default();
        for m in p.methods.values() {
            walk(
                m.body.as_deref().unwrap_or_default(),
                &mut |e| {
                    if let ExprKind::Lambda { body, .. } = &e.kind {
                        out.stmts(p, body);
                    }
                },
                &mut |_| {},
            );
        }
        out.settle(p);
        out
    }

    fn join(&mut self, other: &Reach) {
        self.methods.extend(other.methods.iter().cloned());
        self.kinds.extend(&other.kinds);
    }
}

fn visible(p: &Closed, e: &Expr) -> bool {
    acts(p, &[Stmt { line: e.line, kind: StmtKind::Expr(e.clone()) }])
}

/// Whether anyone could tell that the code ran if the program ended right after it.
pub fn shows(p: &Closed, last: &[Stmt]) -> bool {
    let mut leaves = false;
    walk(last, &mut |_| {}, &mut |s| {
        leaves |= matches!(
            s.kind,
            StmtKind::Return(_) | StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Throw(_)
        );
    });
    leaves || acts(p, last)
}

/// Whether the code, or what it calls, does something that others see: what is only written down in
/// the program itself is gone with it.
fn acts(p: &Closed, body: &[Stmt]) -> bool {
    let mut work: Vec<MethodKey> = Vec::new();
    let mut seen: HashSet<MethodKey> = HashSet::new();
    let look = |body: &[Stmt], work: &mut Vec<MethodKey>| {
        let mut found = false;
        walk(
            body,
            &mut |e| match &e.kind {
                ExprKind::Call { .. } | ExprKind::New { .. } => {
                    let to = crate::there::targets(p, e);
                    found |= to.is_empty();
                    work.extend(to);
                }
                ExprKind::Op(name, _) => {
                    found |= name.starts_with("out.")
                        || name.starts_with("err.")
                        || matches!(name.as_str(), "call" | "sys.exit" | "exc.print");
                }
                _ => {}
            },
            &mut |_| {},
        );
        found
    };
    if look(body, &mut work) {
        return true;
    }
    while let Some(k) = work.pop() {
        if !seen.insert(k.clone()) {
            continue;
        }
        let Some(body) = p.methods.get(&k).and_then(|m| m.body.as_deref()) else { return true };
        let mut raises = false;
        walk(body, &mut |_| {}, &mut |s| raises |= matches!(s.kind, StmtKind::Throw(_)));
        if raises || seen.len() > NEAR || look(body, &mut work) {
            return true;
        }
    }
    false
}

struct Visit<'a> {
    it: &'a Program<'a>,
    method: MethodKey,
    at: (u32, u32),
    around: Vec<String>,
    /// How much of `around` is outside of the function value that is being read.
    outside: usize,
    /// Whether that function value is kept, so that others can run it.
    function: Option<bool>,
    /// The handlers around, and how much of `around` was there before each.
    open: Vec<(usize, usize)>,
    sites: Vec<Site>,
    calls: Vec<Call>,
    handlers: Vec<Handler>,
}

impl<'a> Visit<'a> {
    fn new(it: &'a Program<'a>, method: MethodKey) -> Visit<'a> {
        Visit {
            it,
            method,
            at: (0, 0),
            around: Vec::new(),
            outside: 0,
            function: None,
            open: Vec::new(),
            sites: Vec::new(),
            calls: Vec::new(),
            handlers: Vec::new(),
        }
    }

    fn raise(&mut self, class: &str, by: By) {
        let set = |a: &[String]| -> Set { a.iter().cloned().collect() };
        let site = |method: MethodKey, around: Set| Site {
            method,
            at: self.at,
            class: class.to_string(),
            by,
            around,
            function: self.function.is_some(),
        };
        if self.function == Some(true) {
            self.sites.push(site(functions(), set(&self.around[self.outside..])));
        }
        self.sites.push(site(self.method.clone(), set(&self.around)));
        if by != By::Program {
            for (h, before) in &self.open {
                let catches = self.handlers[*h].catches.len();
                let nearer = set(&self.around[(before + catches).min(self.around.len())..]);
                if caught(self.it.p, class, &nearer) {
                    continue;
                }
                if by == By::Cast {
                    self.handlers[*h].casts = true;
                } else {
                    let leaves = self.function.is_some() && *before < self.outside;
                    self.handlers[*h].sites.push((class.to_string(), leaves));
                }
            }
        }
    }

    /// A failure of one of Core's own operations.
    fn fail(&mut self, kind: &str, by: By) {
        if let Some(class) = self.it.p.failures.get(kind) {
            self.raise(&class.clone(), by);
        }
    }

    fn call(&mut self, to: MethodKey) {
        let to = (self.it.group)(&to);
        let set = |a: &[String]| -> Set { a.iter().cloned().collect() };
        let call = |from: MethodKey, around: Set| Call {
            from,
            to: to.clone(),
            at: self.at.0,
            around,
            near: set(&self.around[self.outside..]),
            function: self.function.is_some(),
        };
        if self.function == Some(true) {
            self.calls.push(call(functions(), set(&self.around[self.outside..])));
        }
        self.calls.push(call(self.method.clone(), set(&self.around)));
        for (h, _) in &self.open {
            self.handlers[*h].calls.push(to.clone());
        }
    }

    /// Opens a handler; `close` takes it back.
    fn handle(&mut self, catches: Vec<String>) {
        let before = self.around.len();
        self.handlers.push(Handler {
            method: (self.it.group)(&self.method),
            catches: catches.iter().cloned().collect(),
            sites: Vec::new(),
            casts: false,
            calls: Vec::new(),
        });
        self.open.push((self.handlers.len() - 1, before));
        self.around.extend(self.handlers[self.handlers.len() - 1].catches.iter().cloned());
    }

    fn close(&mut self) {
        let (_, before) = self.open.pop().expect("a handler is open");
        self.around.truncate(before);
    }

    fn stmts(&mut self, body: &[Stmt]) {
        for s in body {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Try { resources, body, catches, last } => {
                let finally = shows(self.it.p, last);
                if finally {
                    self.handle(vec![ANY.to_string()]);
                }
                if !catches.is_empty() {
                    self.handle(catches.iter().flat_map(|c| c.classes.iter().cloned()).collect());
                }
                // Each is closed after what follows it, whatever that raises.
                for r in resources {
                    self.expr(&r.init);
                    if visible(self.it.p, &r.close) {
                        self.handle(vec![ANY.to_string()]);
                    }
                }
                self.stmts(body);
                for r in resources.iter().rev() {
                    if visible(self.it.p, &r.close) {
                        self.close();
                    }
                    self.expr(&r.close);
                }
                if !catches.is_empty() {
                    self.close();
                }
                for c in catches {
                    self.stmts(&c.body);
                }
                if finally {
                    self.close();
                }
                self.stmts(last);
            }
            StmtKind::Throw(e) => {
                self.expr(e);
                self.at = (0, 0);
                if let Type::Class(c, _) = &e.ty {
                    self.raise(&c.clone(), if of_cast(e) { By::Cast } else { By::Program });
                    // One that was caught before can be of any class below.
                    if !matches!(e.kind, ExprKind::New { .. }) {
                        let p = self.it.p;
                        let all: Set = p.created.iter().chain(p.failures.values()).cloned().collect();
                        for k in all.iter().filter(|k| *k != c && p.extends(k, c)) {
                            self.raise(k, By::Program);
                        }
                    }
                }
            }
            _ => {
                let mut exprs = Vec::new();
                let mut stmts = Vec::new();
                stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
                exprs.into_iter().for_each(|e| self.expr(e));
                stmts.into_iter().for_each(|s| self.stmt(s));
            }
        }
    }

    /// The body of a function value: what it raises leaves it as a panic.
    fn function(&mut self, body: &[Stmt], kept: bool) {
        let outer = (self.function, self.outside);
        self.function = Some(kept || self.function == Some(true));
        self.outside = self.around.len();
        self.stmts(body);
        (self.function, self.outside) = outer;
    }

    /// The kind of the function, if only the program itself calls it.
    fn called(&self, e: &Expr) -> Option<MethodKey> {
        let t = self.it.f.exprs.get(e.id as usize).copied().flatten()?;
        let node = self.it.f.root(t.node);
        self.it.f.called.contains(&node).then(|| functions_of(node))
    }

    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Lambda { body, .. } = &e.kind {
            let Some(key) = self.called(e) else { return self.function(body, true) };
            // Nothing around the place where it is made is around it when it runs.
            let outer = (std::mem::replace(&mut self.method, key), self.function.take(), self.outside);
            let (around, open) = (std::mem::take(&mut self.around), std::mem::take(&mut self.open));
            self.outside = 0;
            self.stmts(body);
            (self.method, self.function, self.outside) = outer;
            (self.around, self.open) = (around, open);
            return;
        }
        let mut exprs = Vec::new();
        let mut stmts = Vec::new();
        children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        let used = matches!(&e.kind, ExprKind::Op(name, _) if !keeps(name));
        for x in exprs {
            match &x.kind {
                ExprKind::Lambda { body, .. } if used => self.function(body, false),
                _ => {
                    self.expr(x);
                    if used && matches!(x.ty, Type::Fn(..)) {
                        self.call(functions());
                    }
                }
            }
        }
        stmts.into_iter().for_each(|s| self.stmt(s));
        self.at = (e.id, e.line);
        for kind in panics(self.it.p, self.it.f, e) {
            self.fail(kind, By::Machine);
        }
        match &e.kind {
            ExprKind::Call { class, method, direct, .. } => {
                if *direct {
                    self.call((class.clone(), method.clone()));
                } else {
                    for (_, owner) in self.it.p.targets(class, method) {
                        self.call((owner, method.clone()));
                    }
                }
            }
            ExprKind::New { ctor, .. } if ctor != "library" => {
                if let Type::Class(c, _) = &e.ty {
                    self.call((c.clone(), ctor.clone()));
                }
            }
            ExprKind::Concat(parts) => self.hidden("text", parts),
            ExprKind::Op(name, args) => {
                self.hidden(name, args);
                if name == "call" {
                    self.call(self.called(&args[0]).unwrap_or_else(functions));
                }
                let frozen = crate::generate::frozen(self.it.f, e);
                let raised = if frozen { Some("Unsupported") } else { raised_by(name) };
                if let Some(f) = raised.filter(|_| !is_fine(name, args) && !self.counted(name, args)) {
                    // A program can say of one operation what it raises.
                    self.fail(if self.it.p.failures.contains_key(name) { name } else { f }, By::Program);
                }
                if name == "non_null" && self.it.f.null(self.it.f.of(&args[0])) {
                    self.fail("Null", By::Program);
                }
                if name == "opt.or_else_throw" {
                    self.fail("Null", By::Program);
                }
            }
            ExprKind::Cast(inner) => {
                if let (Type::Class(to, _), from) = (&e.ty, &inner.ty) {
                    let safe = matches!(from, Type::Class(c, _) if self.it.p.extends(c, to))
                        || matches!(from, Type::Null);
                    if !safe {
                        self.fail("Cast", By::Cast);
                    }
                }
            }
            _ => {}
        }
    }

    /// Whether an operation that fails for a count below zero is given another one.
    fn counted(&self, name: &str, args: &[Expr]) -> bool {
        let count = match name {
            "stream.limit" | "stream.skip" | "str.repeat" => &args[1],
            "list.copies" => &args[0],
            _ => return false,
        };
        Known { positions: &self.it.f.positions, method: &self.method }.natural(count)
    }

    /// The program's own `toString`, `compareTo`, .. that an operation on its objects runs.
    fn hidden(&mut self, op: &str, args: &[Expr]) {
        let has = |words: &[&str]| words.iter().any(|w| op.contains(w));
        let methods: &[&str] = if has(&["text", "out.", "err.", "join", "format", "sb."]) {
            &["toString/0"]
        } else if has(&["compare", "sort", "tree", "heap", "min", "max", "deque."]) {
            &["compareTo/1"]
        } else if has(&["equals", "has", "index_of", "remove", "map.", "set.", "count", "distinct"]) {
            &["equals/1", "hashCode/0", "compareTo/1"]
        } else {
            return;
        };
        fn classes(t: &Type, out: &mut Vec<String>) {
            if let Type::Class(c, _) = t {
                out.push(c.clone());
            }
            t.parts().iter().for_each(|t| classes(t, out));
        }
        // A value of any kind says by what is known of it what it can be.
        fn held(f: &Facts, t: Ty, depth: u32, out: &mut Vec<String>) {
            if let Shape::Class(c) = f.shape(t) {
                out.push(c.clone());
            } else if depth < 4 {
                f.node(t).args.iter().for_each(|a| held(f, *a, depth + 1, out));
            }
        }
        let mut found = Vec::new();
        // The values of a format are items of a list that has no type for them.
        let args: Vec<&Expr> = args
            .iter()
            .flat_map(|a| if let ExprKind::Items(items) = &a.kind { items.iter().collect() } else { vec![a] })
            .collect();
        args.iter().for_each(|a| classes(&a.ty, &mut found));
        for t in args.iter().filter_map(|a| self.it.f.exprs[a.id as usize]) {
            held(self.it.f, t, 0, &mut found);
        }
        found.sort();
        found.dedup();
        for c in found {
            for m in methods {
                for (_, owner) in self.it.p.targets(&c, m) {
                    self.call((owner, m.to_string()));
                }
            }
        }
    }
}

/// Whether the operation keeps a function that it is given, to be run later.
fn keeps(op: &str) -> bool {
    matches!(op, "call" | "entry.new" | "opt.some" | "opt.of_nullable" | "same_value" | "non_null")
        || !op.starts_with("map.compute")
            && ["push", "put", "offer", ".of", ".new", "set.add", "list.set", "insert", "cmp."]
                .iter()
                .any(|w| op.contains(w))
}
