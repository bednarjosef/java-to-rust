//! What each value of the closed program can be: whether it can be missing, whether a text is only
//! ever one of the program's literals, which containers can be the same object, whether anything
//! looks at the order a map keeps, and what an untyped value really holds.
//!
//! Every place that holds a value has a type of nodes. A flow from one place to another makes an
//! edge for what travels with the value (missing, not a literal) and joins the nodes of what is
//! shared by it (a container's elements, its kind). One pass over the program collects both; the
//! edges are then followed from their sources.

mod orders;
mod signed;

use crate::ir::*;
use crate::left::Place;
use crate::positions::Positions;
use crate::specialize::{Closed, MethodKey};
use crate::there::{reads_through, targets};
use crate::touches::Touches;
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;

pub type Q = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ty {
    pub node: u32,
    /// Whether the value can be missing.
    pub null: Q,
    /// Whether a text can be other than a literal of the program.
    pub dynamic: Q,
    /// Whether a text or a character can be other than ASCII. In a text that cannot, every
    /// position is a byte.
    pub wide: Q,
    /// Whether it can be a container that refuses changes.
    pub frozen: Q,
    /// Whether it can be a container that takes them.
    pub open: Q,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shape {
    Unknown,
    Void,
    Prim(Type),
    Str,
    Class(String),
    /// A library's value: a document, a path.
    Lib(String),
    Array,
    List,
    Deque,
    Set,
    Map,
    Entry,
    Opt,
    Iter,
    Stream,
    Builder,
    Random,
    Input,
    /// What is left of a text's lines.
    Lines,
    Collector,
    Fn,
    /// A thread that gives a value in the end.
    Task,
    /// What is behind a lock.
    Guarded,
}

/// How a map or set was made, or that a queue is a heap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Made {
    Hash,
    Linked,
    Tree,
    /// Its keys are found by where they are, whatever their equals says.
    Identity,
    Heap,
}

#[derive(Clone, Debug)]
pub struct Node {
    parent: u32,
    pub shape: Shape,
    pub args: Vec<Ty>,
    pub made: BTreeSet<Made>,
    /// Something can tell the order of a map's or a set's elements.
    pub ordered: bool,
    /// Something changes it after it is made.
    pub written: bool,
    /// Something asks which one it is, and not what is in it: `list == other`.
    pub told_apart: bool,
    /// Something refuses to change: the program can tell that it is a read-only one.
    pub frozen: bool,
    /// It refuses only to get longer or shorter: each of its elements can be another one.
    pub settable: bool,
    /// Its elements are in an order of the program's own (a function), not their natural one.
    pub by: bool,
    /// It holds values of unlike kinds, and these are the kinds, each with what it holds.
    pub mixed: bool,
    kinds: Vec<(Shape, Vec<Ty>)>,
}

pub struct Facts {
    pub nodes: Vec<Node>,
    edges: Vec<Vec<Q>>,
    pub on: Vec<bool>,
    pub exprs: Vec<Option<Ty>>,
    pub locals: HashMap<(MethodKey, String), Ty>,
    pub fields: HashMap<(String, String), Ty>,
    pub statics: HashMap<(String, String), Ty>,
    pub returns: HashMap<MethodKey, Ty>,
    pub messages: HashMap<String, Ty>,
    /// Reads of locals that can be missing, at places where a test has shown that they are not.
    pub narrowed: HashSet<ExprId>,
    /// The same for what fields and containers hold.
    pub there: HashSet<ExprId>,
    /// Where something is taken out of a container that is not empty.
    pub filled: HashSet<ExprId>,
    /// The kinds of queues that something is put in front of, by their nodes.
    pub stacks: HashSet<u32>,
    /// Classes whose objects are compared with one another by identity.
    pub identity: HashSet<String>,
    pub errors: Vec<Place>,
    /// Which whole numbers are positions.
    pub positions: Positions,
    /// The containers that are only written before anything else has them, by their nodes.
    pub settled: HashSet<u32>,
    /// The fields that get their values while nobody else has the object, as they are written there.
    pub given_first: HashSet<ExprId>,
    /// The classes whose objects get containers filled after they are made.
    pub begun: HashSet<String>,
    /// What the changes of containers change: the expressions that give them.
    pub writes: HashSet<ExprId>,
    /// The nodes of an `i32` and an `i64` that are no place's, and of the `usize` in place of each.
    numbers: [(u32, u32); 2],
    /// The arrays that methods are only lent, by their nodes: the parameter, and one that it is given.
    pub lent: Vec<(crate::lent::Place, u32, u32)>,
    /// Those of them that hold the same kind of elements because of that: the first one of them for
    /// each, and all of them for that.
    alike: (HashMap<u32, u32>, HashMap<u32, Vec<u32>>),
    /// The lengths of the arrays that are Rust's own, by their nodes.
    pub fixed: HashMap<u32, usize>,
    /// The functions that capture nothing where they are kept, by their nodes.
    pub pointers: HashSet<u32>,
    /// The indices that are in their arrays for sure.
    pub within: HashSet<ExprId>,
    /// The functions that only the program itself calls, by their nodes.
    pub called: HashSet<u32>,
    /// The methods that give an `Ordering`, where Java gives a number.
    pub orders: BTreeSet<MethodKey>,
    /// The nodes of arrays that are filled from empty ones: they do not keep their lengths.
    pub growing: Vec<u32>,
    /// Whether a pattern of the program looks around or goes back to what a part of it matched.
    pub fancy: bool,
    /// Whether a text of the program holds a character that takes two of Java's `char`s.
    pub paired: bool,
    /// The objects that are filled in before anyone else has them.
    pub young: crate::young::Young,
}

/// Where something of a kind is: that is the same in the next version of the program, where the kinds
/// have other numbers.
pub enum Spot {
    Field((String, String)),
    Static((String, String)),
    Expr(ExprId),
}

impl Facts {
    /// Where the values of the kind are, at least in some places.
    pub fn spots(&self, kind: u32) -> Vec<Spot> {
        let is = |t: &Ty| self.root(t.node) == kind;
        let mut fields: Vec<_> = self.fields.iter().filter(|(_, t)| is(t)).map(|(k, _)| k.clone()).collect();
        let mut statics: Vec<_> =
            self.statics.iter().filter(|(_, t)| is(t)).map(|(k, _)| k.clone()).collect();
        fields.sort();
        statics.sort();
        let exprs = self.exprs.iter().enumerate().filter(|(_, t)| t.as_ref().is_some_and(is));
        let exprs = exprs.map(|(i, _)| Spot::Expr(i as ExprId)).take(16);
        fields
            .into_iter()
            .map(Spot::Field)
            .chain(statics.into_iter().map(Spot::Static))
            .chain(exprs)
            .collect()
    }

    /// The kind of what is there, if something is.
    pub fn kind_at(&self, spot: &Spot) -> Option<u32> {
        let ty = match spot {
            Spot::Field(k) => self.fields.get(k),
            Spot::Static(k) => self.statics.get(k),
            Spot::Expr(id) => self.exprs.get(*id as usize)?.as_ref(),
        };
        ty.map(|t| self.root(t.node))
    }
}

/// What was found out about two classes, by their names.
type Pairs<T> = std::cell::RefCell<HashMap<String, HashMap<String, T>>>;

/// How a local is known to be there.
#[derive(Clone, Copy, PartialEq)]
enum Known {
    /// A test has shown it, or what it has got.
    Shown,
    /// The program has read through it, which would have failed.
    Read,
}

/// The local that is read, if it is one that can be without a value.
fn local(e: &Expr) -> Option<String> {
    match &e.kind {
        ExprKind::Local(n) if !e.ty.is_prim() => Some(n.clone()),
        ExprKind::Cast(inner) if !e.ty.is_prim() => local(inner),
        _ => None,
    }
}

fn once<T: Clone>(known: &Pairs<T>, x: &str, y: &str, find: impl FnOnce() -> T) -> T {
    if let Some(found) = known.borrow().get(x).and_then(|all| all.get(y)) {
        return found.clone();
    }
    let found = find();
    known.borrow_mut().entry(x.to_string()).or_default().insert(y.to_string(), found.clone());
    found
}

struct Infer<'a> {
    p: &'a Closed,
    /// Whether an object can be of both classes, or both extend one, and the nearest that both do.
    related: Pairs<bool>,
    above: Pairs<Option<String>>,
    f: Facts,
    method: MethodKey,
    line: u32,
    /// The locals that are there where the code is, and how that is known.
    known: HashMap<String, Known>,
    returns: Vec<Ty>,
    yields: Vec<Ty>,
    /// Streams whose elements come out the same in whatever order they come.
    any_order: HashSet<ExprId>,
    /// Containers whose order gives that of others, and those others.
    follows: Vec<(Ty, Ty)>,
    touches: Option<Touches>,
    /// The steps of loops that go no further than a letter.
    letters: HashSet<ExprId>,
    /// The keys, values and entries of maps, each with its map.
    views: Vec<(Ty, Ty)>,
    /// The elements of new arrays, of which it is only seen later what they are.
    made: Vec<Ty>,
    /// Whether what goes into a queue can be missing, and whether its elements can, with the queue.
    puts: Vec<(u32, u32, Ty)>,
    /// What goes into containers without edges yet, for [`Infer::kept`] to decide about.
    kept: Vec<(Q, Q)>,
    /// What a container gives where it may have nothing.
    sought: Vec<Q>,
    /// What the program tests for being there, or shows.
    asked: Vec<Q>,
    /// The elements that a loop reads through each time, with its name for them.
    walked: HashSet<(Q, Q)>,
    /// The changes of containers: what is changed, and its node.
    writes: Vec<(ExprId, u32)>,
    there: crate::there::There,
    lent: HashSet<crate::lent::Place>,
    why: Option<Box<crate::why::Why>>,
}

pub fn infer(p: &Closed) -> Facts {
    let _unchanged = p.unchanged();
    let facts = Facts {
        nodes: Vec::new(),
        // The one at 0 stands for what is never so.
        edges: vec![Vec::new()],
        on: vec![false],
        exprs: vec![None; p.exprs as usize + 1],
        locals: HashMap::new(),
        fields: HashMap::new(),
        statics: HashMap::new(),
        returns: HashMap::new(),
        messages: HashMap::new(),
        narrowed: HashSet::new(),
        there: HashSet::new(),
        filled: HashSet::new(),
        stacks: HashSet::new(),
        identity: HashSet::new(),
        errors: Vec::new(),
        positions: Positions::default(),
        writes: HashSet::new(),
        settled: HashSet::new(),
        given_first: HashSet::new(),
        begun: HashSet::new(),
        numbers: [(0, 0); 2],
        lent: Vec::new(),
        alike: Default::default(),
        fixed: HashMap::new(),
        pointers: HashSet::new(),
        within: HashSet::new(),
        called: HashSet::new(),
        young: Default::default(),
        orders: BTreeSet::new(),
        growing: Vec::new(),
        fancy: false,
        paired: false,
    };
    let method = (String::new(), String::new());
    let mut i = Infer {
        p,
        related: Pairs::default(),
        above: Pairs::default(),
        f: facts,
        method,
        line: 0,
        known: HashMap::new(),
        returns: Vec::new(),
        any_order: HashSet::new(),
        follows: Vec::new(),
        touches: None,
        yields: Vec::new(),
        letters: HashSet::new(),
        views: Vec::new(),
        made: Vec::new(),
        puts: Vec::new(),
        kept: Vec::new(),
        sought: Vec::new(),
        asked: Vec::new(),
        walked: HashSet::new(),
        writes: Vec::new(),
        there: crate::there::find(p),
        lent: crate::lent::find(p),
        why: crate::why::Why::asked(),
    };
    for (name, c) in &p.classes {
        for field in &c.fields {
            let ty = i.fresh(&field.ty);
            i.f.fields.insert((name.clone(), field.name.clone()), ty);
        }
        if c.kind == ClassKind::Exception {
            let ty = i.fresh(&Type::Str);
            i.f.messages.insert(name.clone(), ty);
        }
    }
    for s in &p.statics {
        let ty = i.fresh(&s.ty);
        i.f.statics.insert((s.class.clone(), s.name.clone()), ty);
        // A number or a truth value without a first value is zero or false.
        let key = (s.class.clone(), s.name.clone());
        let empty = i.there.empty.contains(&key) || p.given.contains(&key);
        if s.init.is_none() && !s.ty.is_prim() && !empty {
            i.mark(ty.null);
        }
    }
    for (k, m) in &p.methods {
        for param in &m.params {
            let ty = i.fresh(&param.ty);
            i.f.locals.insert((k.clone(), param.name.clone()), ty);
        }
        let ret = i.fresh(&m.ret);
        i.f.returns.insert(k.clone(), ret);
    }
    i.overrides();
    // The program's arguments are texts that are made when it starts.
    for param in &p.methods[&p.entry].params {
        let list = i.f.locals[&(p.entry.clone(), param.name.clone())];
        if let Some(text) = i.f.node(list).args.first().copied() {
            i.mark(text.dynamic);
        }
    }
    for s in &p.statics {
        if let Some(init) = &s.init {
            i.method = (s.class.clone(), format!("static {}", s.name));
            let from = i.expr(init);
            let to = i.f.statics[&(s.class.clone(), s.name.clone())];
            i.flow(from, to);
        }
    }
    for (name, c) in &p.classes {
        for constant in &c.constants {
            i.method = (name.clone(), format!("constant {}", constant.name));
            let args: Vec<Ty> = constant.args.iter().map(|a| i.expr(a)).collect();
            i.arguments(&(name.clone(), constant.ctor.clone()), &args);
        }
    }
    for (k, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        i.method = k.clone();
        i.known.clear();
        i.returns = vec![i.f.returns[k]];
        if let Some(fault) = crate::left::method(k, || _ = i.stmts(body)) {
            let line = i.line;
            i.f.errors.push(Place { line, ..fault });
            continue;
        }
        if m.kind == MethodKind::Ctor && p.created.contains(&k.0) {
            let plan = crate::construct::plan(body);
            let mut at = vec![k.0.clone()];
            while let Some(c) = at.pop() {
                for f in &p.classes[&c].fields {
                    let empty = i.there.empty.contains(&(c.clone(), f.name.clone()));
                    if !f.ty.is_prim() && !empty && !plan.fields.iter().any(|x| x == &f.name) {
                        let ty = i.f.fields[&(c.clone(), f.name.clone())];
                        i.mark(ty.null);
                    }
                }
                at.extend(p.supers(&c).map(str::to_string));
            }
        }
    }
    i.keep_views();
    for (from, to, queue) in std::mem::take(&mut i.puts) {
        if !i.node(queue).made.contains(&Made::Heap) {
            i.kept.push((from, to));
        }
    }
    // The rest of the program says what the array holds: numbers are never missing.
    for element in std::mem::take(&mut i.made) {
        if !matches!(i.f.shape(element), Shape::Prim(_)) {
            i.mark(element.null);
        }
    }
    i.kept();
    i.solve();
    if let Some(why) = &i.why {
        why.write(&i.f);
    }
    i.f.sort_keys();
    let settled = crate::settled::find(p, &i.f, &i.writes);
    (i.f.settled, i.f.given_first, i.f.begun) = (settled.nodes, settled.fields, settled.begun);
    i.f.young = crate::young::find(p);
    i.f.lends();
    i.f.writes = i.writes.iter().map(|(e, _)| *e).collect();
    i.f.there = std::mem::take(&mut i.there.values);
    i.f.filled = std::mem::take(&mut i.there.filled);
    for id in crate::byte_places::find(p, &i.f) {
        if let Some(ty) = &mut i.f.exprs[id as usize] {
            ty.wide = 0;
        }
    }
    i.f
}

impl Facts {
    /// A set that a hash map or another set has as a key is sorted: Rust's hash sets have no hash.
    fn sort_keys(&mut self) {
        let keys: Vec<u32> = (0..self.nodes.len() as u32)
            .filter(|n| self.root(*n) == *n)
            .filter(|n| matches!(self.nodes[*n as usize].shape, Shape::Set | Shape::Map))
            .map(|n| self.root(self.nodes[n as usize].args[0].node))
            .collect();
        for mut key in keys {
            while matches!(self.nodes[key as usize].shape, Shape::Set) {
                let inner = self.root(self.nodes[key as usize].args[0].node);
                let ordered =
                    matches!(&self.nodes[inner as usize].shape, Shape::Prim(_) | Shape::Str | Shape::Set);
                if ordered && !self.nodes[key as usize].made.contains(&Made::Linked) {
                    self.nodes[key as usize].made.insert(Made::Tree);
                }
                key = inner;
            }
        }
    }

    /// What the arrays that methods are lent have in common with those that they are given.
    fn lends(&mut self) {
        let mut lent = std::mem::take(&mut self.lent);
        for (_, to, from) in &mut lent {
            (*to, *from) = (self.root(*to), self.root(*from));
        }
        lent.retain(|(_, to, from)| to != from);
        // To the method it is one that changes, though not there.
        loop {
            let mut more = false;
            for (_, to, from) in &lent {
                let changes = self.nodes[*from as usize].written && !self.settled.contains(from);
                if changes && !std::mem::replace(&mut self.nodes[*to as usize].written, true) {
                    more = true;
                }
            }
            if !more {
                break;
            }
        }
        let (first, all) = &mut self.alike;
        for (_, to, from) in &lent {
            let [a, b] = [*to, *from].map(|n| *first.entry(n).or_insert(n));
            all.entry(a).or_insert_with(|| vec![a]);
            let more = if a == b { Vec::new() } else { all.remove(&b).unwrap_or_else(|| vec![b]) };
            for n in more {
                first.insert(n, a);
                all.get_mut(&a).expect("it is there").push(n);
            }
        }
        self.lent = lent;
    }

    /// Whether it is the array of a parameter that methods only look at.
    pub fn is_lent(&self, t: Ty) -> bool {
        let node = self.root(t.node);
        self.lent.iter().any(|(_, to, _)| *to == node)
    }

    /// The node that stands for all containers whose elements are of the kind of those of `n`.
    pub fn first_alike(&self, n: u32) -> u32 {
        let n = self.root(n);
        self.alike.0.get(&n).copied().unwrap_or(n)
    }

    /// The parameters that are lent arrays, if arrays of the node are among those that go there.
    pub fn tied(&self, node: u32) -> impl Iterator<Item = &crate::lent::Place> {
        let first = self.first_alike(node);
        self.lent.iter().filter(move |(_, to, _)| self.first_alike(*to) == first).map(|(p, ..)| p)
    }

    /// Some of the places that have values of the kind, for messages.
    pub fn places_of(&self, node: u32) -> String {
        let is = |t: &Ty| self.root(t.node) == self.root(node);
        let fields = self.fields.iter().filter(|(_, t)| is(t)).map(|((c, x), _)| format!("{c}.{x}"));
        let locals = self.locals.iter().filter(|(_, t)| is(t));
        let mut all: Vec<String> = fields.collect();
        if all.is_empty() {
            all.extend(locals.map(|(((c, m), n), _)| format!("{n} of {c}.{m}")));
        }
        all.sort();
        all.truncate(4);
        all.join(", ")
    }

    pub fn root(&self, mut n: u32) -> u32 {
        while self.nodes[n as usize].parent != n {
            n = self.nodes[n as usize].parent;
        }
        n
    }

    pub fn node(&self, t: Ty) -> &Node {
        &self.nodes[self.root(t.node) as usize]
    }

    /// The type of what the node is, for one that nothing is asked of but its node.
    pub fn whole(&self, node: u32) -> Ty {
        Ty { node, null: 0, dynamic: 0, wide: 0, frozen: 0, open: 0 }
    }

    /// The length of an array whose length is part of its type.
    pub fn length(&self, t: Ty) -> Option<usize> {
        self.fixed.get(&self.root(t.node)).copied()
    }

    /// Whether the functions of the type are plain `fn`s.
    pub fn is_pointer(&self, t: Ty) -> bool {
        self.pointers.contains(&self.root(t.node))
    }

    fn add(&mut self, shape: Shape, args: Vec<Ty>) -> u32 {
        let node = self.nodes.len() as u32;
        self.nodes.push(Node {
            parent: node,
            shape,
            args,
            made: BTreeSet::new(),
            ordered: false,
            written: false,
            told_apart: false,
            frozen: false,
            settable: false,
            by: false,
            mixed: false,
            kinds: Vec::new(),
        });
        node
    }

    /// Gives the places that are a `usize` that type.
    pub fn set_sizes(&mut self) {
        for (i, ty) in [Type::I32, Type::I64].into_iter().enumerate() {
            let int = self.add(Shape::Prim(ty), Vec::new());
            self.numbers[i] = (int, self.add(Shape::Prim(Type::Size), Vec::new()));
        }
        let sizes = self.numbers.map(|n| n.1);
        let wide: HashSet<u32> = (0..self.nodes.len() as u32)
            .filter(|n| self.nodes[self.root(*n) as usize].shape == Shape::Prim(Type::I64))
            .collect();
        let size = |node: u32| sizes[usize::from(wide.contains(&node))];
        let at = &self.positions;
        let locals = self.locals.iter_mut().filter(|((m, n), _)| at.size(m, n)).map(|p| p.1);
        let fields = self.fields.iter_mut().filter(|((c, n), _)| at.field(c, n)).map(|p| p.1);
        let statics = self.statics.iter_mut().filter(|((c, n), _)| at.fixed(c, n)).map(|p| p.1);
        let results = self.returns.iter_mut().filter(|(m, _)| at.result(m)).map(|p| p.1);
        locals.chain(fields).chain(statics).chain(results).for_each(|t| t.node = size(t.node));
        for e in &at.sized {
            if let Some(t) = &mut self.exprs[*e as usize] {
                t.node = size(t.node);
            }
        }
        for (first, i) in at.containers() {
            for n in self.alike.1.get(&first).unwrap_or(&vec![first]) {
                let element = &mut self.nodes[*n as usize].args[i];
                element.node = size(element.node);
            }
        }
    }

    /// The type of what a place of type `t` holds once it is an `i32`.
    pub fn int(&self, t: Ty) -> Ty {
        Ty { node: self.numbers[usize::from(t.node == self.numbers[1].1)].0, ..t }
    }

    /// The type of a place of type `t` that is a `usize`.
    pub fn size(&self, t: Ty) -> Ty {
        let wide = self.numbers[1].1 == t.node || *self.shape(t) == Shape::Prim(Type::I64);
        Ty { node: self.numbers[usize::from(wide)].1, ..t }
    }

    /// The classes whose objects are told apart by which one they are: some are compared by that, or
    /// are looked for by it.
    pub fn told_apart(&self, p: &Closed) -> std::collections::BTreeSet<String> {
        let mut out: std::collections::BTreeSet<String> = self.identity.iter().cloned().collect();
        for n in self.nodes.iter().filter(|n| matches!(n.shape, Shape::Map | Shape::Set)) {
            if let Some(Shape::Class(c)) = n.args.first().map(|k| self.shape(*k))
                && matches!(p.classes[c].kind, ClassKind::Class | ClassKind::Interface)
                && p.targets(c, "equals/1").is_empty()
            {
                out.insert(c.clone());
            }
        }
        out
    }

    /// Whether the program has values of the library's type.
    pub fn uses_library(&self, name: &str) -> bool {
        self.nodes.iter().any(|n| matches!(&n.shape, Shape::Lib(of) if of == name))
    }

    pub fn shape(&self, t: Ty) -> &Shape {
        &self.node(t).shape
    }

    /// Whether it is a number that threads can share.
    pub fn is_atomic(&self, t: Ty) -> bool {
        matches!(self.shape(t), Shape::Lib(name) if crate::kinds::is_atomic(name))
    }

    /// Whether threads can change it that have no more than a loan of it.
    pub fn takes_turns(&self, t: Ty) -> bool {
        *self.shape(t) == Shape::Guarded || self.is_atomic(t)
    }

    /// What a value of type `like` holds, where the place can hold values of other kinds, too.
    pub fn args_as(&self, t: Ty, like: &crate::ir::Type) -> Vec<Ty> {
        let n = self.node(t);
        let fits = |s: &Shape| crate::unions::shape_like(like, s);
        if fits(&n.shape) {
            return n.args.clone();
        }
        n.kinds.iter().find(|(s, _)| fits(s)).map(|(_, a)| a.clone()).unwrap_or_default()
    }

    /// Whether lists and sets come together there.
    pub fn holds_both(&self, t: Ty) -> bool {
        let has = |s: &[Shape]| self.node(t).kinds.iter().any(|(k, _)| s.contains(k));
        has(&[Shape::List, Shape::Deque]) && has(&[Shape::Set])
    }

    /// What a container holds; of something that is left open, no more is known.
    pub fn arg(&self, t: Ty, i: usize) -> Ty {
        self.node(t).args.get(i).copied().unwrap_or(t)
    }

    pub fn grows(&self, array: Ty) -> bool {
        self.growing.iter().any(|n| self.root(*n) == self.root(array.node))
    }

    pub fn null(&self, t: Ty) -> bool {
        self.on[t.null as usize]
    }

    pub fn dynamic(&self, t: Ty) -> bool {
        self.on[t.dynamic as usize]
    }

    /// Whether it is a container that refuses changes.
    pub fn frozen(&self, t: Ty) -> bool {
        self.on[t.frozen as usize] && !self.on[t.open as usize]
    }

    pub fn wide(&self, t: Ty) -> bool {
        self.on[t.wide as usize] || *self.shape(t) == Shape::Builder && self.wide(self.arg(t, 0))
    }

    pub fn of(&self, e: &Expr) -> Ty {
        let known = self.exprs.get(e.id as usize).copied().flatten();
        known.unwrap_or_else(|| panic!("no type for the expression on line {}: {:?}", e.line, e.kind))
    }

    /// The same for a place that the program does not name itself, if it is known.
    pub fn of_place(&self, e: &Expr) -> Option<Ty> {
        self.exprs.get(e.id as usize).copied().flatten().or_else(|| match &e.kind {
            ExprKind::Field { class, name, .. } => self.fields.get(&(class.clone(), name.clone())).copied(),
            ExprKind::Index { array, .. } => self.of_place(array).map(|t| self.arg(t, 0)),
            _ => None,
        })
    }
}

impl Infer<'_> {
    fn q(&mut self) -> Q {
        self.f.edges.push(Vec::new());
        self.f.on.push(false);
        self.f.on.len() as Q - 1
    }

    fn mark(&mut self, q: Q) {
        self.f.on[q as usize] = true;
        if let Some(why) = &mut self.why {
            why.begins(q, &self.method, self.line);
        }
    }

    fn edge(&mut self, from: Q, to: Q) {
        // What is certain at 0 stays so whatever it is compared or joined with.
        if from != to && to != 0 {
            self.f.edges[from as usize].push(to);
            if let Some(why) = &mut self.why {
                why.leads(from, to, &self.method, self.line);
            }
        }
    }

    /// The program tests whether it is there, or shows it.
    fn ask(&mut self, q: Q) {
        self.asked.push(q);
        if let Some(why) = &mut self.why {
            why.asks(q, &self.method, self.line);
        }
    }

    fn solve(&mut self) {
        let mut work: Vec<Q> = (0..self.f.on.len() as Q).filter(|q| self.f.on[*q as usize]).collect();
        while let Some(q) = work.pop() {
            for to in std::mem::take(&mut self.f.edges[q as usize]) {
                if !std::mem::replace(&mut self.f.on[to as usize], true) {
                    if let Some(why) = &mut self.why {
                        why.found(q, to);
                    }
                    work.push(to);
                }
            }
        }
        loop {
            let seen = |t: Ty, i: &Self| i.f.node(t).ordered;
            let more: Vec<Ty> = self
                .follows
                .iter()
                .filter(|(a, b)| seen(*b, self) && !seen(*a, self))
                .map(|(a, _)| *a)
                .collect();
            if more.is_empty() {
                break;
            }
            for t in more {
                self.node(t).ordered = true;
            }
        }
    }

    /// A method and those that override it are called in the same way, so they take and give their
    /// values in the same form.
    fn overrides(&mut self) {
        let p = self.p;
        let keys: Vec<&MethodKey> = p.methods.keys().collect();
        for (class, method) in &keys {
            if method.starts_with('<')
                || p.methods[&(class.clone(), method.clone())].kind != MethodKind::Instance
            {
                continue;
            }
            let mut owners: Vec<String> = p.targets(class, method).into_iter().map(|(_, o)| o).collect();
            owners.push(class.clone());
            for c in p.all_supers(class) {
                // An interface that has no code of its own still brings its classes together, and
                // every object has a text, whether its class says so or not.
                if c != class
                    && (p.declares(c, method) || crate::ir::ASKED.contains(&method.as_str()))
                    && p.classes.get(c).is_some_and(|c| c.kind != ClassKind::Exception)
                {
                    owners.extend(p.targets(c, method).into_iter().map(|(_, o)| o));
                }
            }
            owners.sort();
            owners.dedup();
            let first = (owners[0].clone(), method.to_string());
            for o in &owners[1..] {
                let other = (o.clone(), method.to_string());
                let (Some(a), Some(b)) =
                    (self.f.returns.get(&first).copied(), self.f.returns.get(&other).copied())
                else {
                    continue;
                };
                self.method = other.clone();
                let known = self.f.errors.len();
                self.same(a, b);
                for (x, y) in p.methods[&first].params.iter().zip(&p.methods[&other].params) {
                    // Two `equals` that are only ever given objects of their own classes.
                    if let ("equals/1", Type::Class(x, _), Type::Class(y, _)) =
                        (method.as_str(), &x.ty, &y.ty)
                        && !p.extends(x, y)
                        && !p.extends(y, x)
                    {
                        continue;
                    }
                    let a = self.f.locals[&(first.clone(), x.name.clone())];
                    let b = self.f.locals[&(other.clone(), y.name.clone())];
                    self.same(a, b);
                }
                // One of the two is refused, and is called as the other is from then on.
                self.f.errors[known..].iter_mut().for_each(|e| e.methods.push(first.clone()));
            }
        }
    }

    fn new(&mut self, shape: Shape, args: Vec<Ty>) -> Ty {
        let node = self.f.add(shape, args);
        self.ty(node)
    }

    fn ty(&mut self, node: u32) -> Ty {
        Ty { node, null: self.q(), dynamic: self.q(), wide: self.q(), frozen: self.q(), open: self.q() }
    }

    fn freeze(&mut self, t: Ty) {
        self.node(t).frozen = true;
        self.mark(t.frozen);
    }

    fn fresh(&mut self, t: &Type) -> Ty {
        let one = |s: &mut Self, shape, t: &Type| {
            let a = s.fresh(t);
            s.new(shape, vec![a])
        };
        let two = |s: &mut Self, shape, k: &Type, v: &Type| {
            let args = vec![s.fresh(k), s.fresh(v)];
            s.new(shape, args)
        };
        match t {
            Type::Void => self.new(Shape::Void, vec![]),
            Type::Null | Type::Any | Type::Var(_) => self.new(Shape::Unknown, vec![]),
            Type::Str => self.new(Shape::Str, vec![]),
            Type::Builder => {
                // Its characters, which every name for it shares.
                let c = self.new(Shape::Prim(Type::Char), vec![]);
                self.new(Shape::Builder, vec![c])
            }
            Type::Random => self.new(Shape::Random, vec![]),
            Type::Input => self.new(Shape::Input, vec![]),
            Type::Lib(name) if name == "Lines" => self.new(Shape::Lines, vec![]),
            // A pattern has to know the texts that it looks through.
            Type::Lib(name) if name == "Pattern" => {
                let text = self.new(Shape::Str, vec![]);
                self.new(Shape::Lib(name.clone()), vec![text])
            }
            Type::Lib(name) => self.new(Shape::Lib(name.clone()), vec![]),
            Type::Class(c, _) => self.new(Shape::Class(c.clone()), vec![]),
            Type::Boxed(t) => self.fresh(t),
            Type::Array(t) => one(self, Shape::Array, t),
            Type::List(t) => one(self, Shape::List, t),
            Type::Deque(t) => one(self, Shape::Deque, t),
            Type::Set(t) => one(self, Shape::Set, t),
            Type::Opt(t) => one(self, Shape::Opt, t),
            Type::Task(t) => one(self, Shape::Task, t),
            Type::Guarded(t) => one(self, Shape::Guarded, t),
            Type::Iter(t) => one(self, Shape::Iter, t),
            Type::Stream(t) => one(self, Shape::Stream, t),
            Type::Map(k, v) => two(self, Shape::Map, k, v),
            Type::Entry(k, v) => two(self, Shape::Entry, k, v),
            Type::Tuple(parts) => {
                let args = parts.iter().map(|t| self.fresh(t)).collect();
                self.new(Shape::Entry, args)
            }
            Type::Collector(k, v) => two(self, Shape::Collector, k, v),
            Type::Fn(p, r) => {
                let mut args: Vec<Ty> = p.iter().map(|t| self.fresh(t)).collect();
                args.push(self.fresh(r));
                self.new(Shape::Fn, args)
            }
            prim => self.new(Shape::Prim(prim.clone()), vec![]),
        }
    }

    fn root(&mut self, n: u32) -> u32 {
        let root = self.f.root(n);
        self.f.nodes[n as usize].parent = root;
        root
    }

    fn node(&mut self, t: Ty) -> &mut Node {
        let r = self.root(t.node);
        &mut self.f.nodes[r as usize]
    }

    /// The types that the type is made of. Among values of many kinds, one that was cast has those
    /// that its own type names.
    fn args(&mut self, t: Ty) -> &[Ty] {
        let root = self.root(t.node);
        let own = !self.f.nodes[t.node as usize].args.is_empty() && self.f.nodes[root as usize].mixed;
        &self.f.nodes[if own { t.node } else { root } as usize].args
    }

    fn arg(&mut self, t: Ty, i: usize) -> Ty {
        match self.args(t).get(i) {
            Some(a) => *a,
            None => self.new(Shape::Unknown, vec![]),
        }
    }

    fn unify(&mut self, a: u32, b: u32) {
        let (a, b) = (self.root(a), self.root(b));
        if a == b {
            return;
        }
        let from = self.f.nodes[b as usize].clone();
        let into = &mut self.f.nodes[a as usize];
        let args = into.args.clone();
        if into.mixed || from.mixed || self.unlike(a, b) {
            return self.mix(a, b);
        }
        let both = match (&self.f.nodes[a as usize].shape, &from.shape) {
            (Shape::Class(x), Shape::Class(y)) if !self.p.extends(x, y) && !self.p.extends(y, x) => {
                once(&self.above, x, y, || self.above(x, y))
            }
            _ => None,
        };
        let into = &mut self.f.nodes[a as usize];
        if let Some(both) = both {
            into.shape = Shape::Class(both);
        }
        match (&into.shape, &from.shape) {
            (Shape::Unknown, _) => {
                into.shape = from.shape.clone();
                into.args = from.args.clone();
            }
            (_, Shape::Unknown) => {}
            (Shape::List, Shape::Deque) => into.shape = Shape::Deque,
            // An array that the program looks at as a list.
            (Shape::Array, Shape::List) => into.shape = Shape::List,
            // The wider of the two, where one extends the other.
            (Shape::Class(x), Shape::Class(y)) if x != y && self.p.extends(x, y) => {
                into.shape = from.shape.clone();
            }
            _ => {}
        }
        let into = &mut self.f.nodes[a as usize];
        into.made.extend(from.made.iter().copied());
        into.ordered |= from.ordered;
        into.written |= from.written;
        into.told_apart |= from.told_apart;
        into.frozen |= from.frozen;
        into.settable |= from.settable;
        into.by |= from.by;
        self.f.nodes[b as usize].parent = a;
        for (x, y) in args.iter().zip(&from.args) {
            self.same(*x, *y);
        }
    }

    /// The class of the program that both extend, the nearest one.
    fn above(&self, x: &str, y: &str) -> Option<String> {
        let both = |c: &&String| self.p.extends(x, c) && self.p.extends(y, c);
        let all: Vec<&String> = self.p.classes.keys().filter(both).collect();
        all.iter().find(|c| all.iter().all(|other| self.p.extends(c, other))).map(|c| c.to_string())
    }

    /// Whether no value can be both what `a` holds and what `b` holds.
    fn unlike(&self, a: u32, b: u32) -> bool {
        match (&self.f.nodes[a as usize].shape, &self.f.nodes[b as usize].shape) {
            (Shape::Unknown, _) | (_, Shape::Unknown) => false,
            (Shape::List | Shape::Deque, Shape::List | Shape::Deque) => false,
            (Shape::Array, Shape::List) | (Shape::List, Shape::Array) => !self.p.listed,
            (Shape::Class(x), Shape::Class(y)) => {
                let related = |x: &str, y: &str| {
                    self.p.classes.keys().any(|c| self.p.extends(c, x) && self.p.extends(c, y))
                        || self.p.classes.keys().any(|c| self.p.extends(x, c) && self.p.extends(y, c))
                };
                x != y && !once(&self.related, x, y, || related(x, y))
            }
            (x, y) => x != y,
        }
    }

    /// Brings together places that hold unlike values.
    fn refuse(&mut self, text: String, what: String, line: u32) {
        let methods = vec![self.method.clone()];
        self.f.errors.push(Place { text, what, methods, line, records: Vec::new() });
    }

    fn mix(&mut self, a: u32, b: u32) {
        let from = self.f.nodes[b as usize].clone();
        let into = self.f.nodes[a as usize].clone();
        if let (x, y) = (&into.shape, &from.shape)
            && self.unlike(a, b)
            && !matches!((x, y), (Shape::Class(_), Shape::Class(_)))
        {
            let message = format!("one variable holds both {} and {}", describe(x), describe(y));
            let place = self.p.place_in(&self.method, self.line);
            let text = format!("{place}: {message} (in {} {})", self.method.0, self.method.1);
            self.refuse(text, message, self.line);
        }
        self.f.nodes[b as usize].parent = a;
        let kinds = |n: &Node| {
            if n.kinds.is_empty() && n.shape != Shape::Unknown {
                vec![(n.shape.clone(), n.args.clone())]
            } else {
                n.kinds.clone()
            }
        };
        let (mut all, more) = (kinds(&into), kinds(&from));
        let mut same = Vec::new();
        for (shape, args) in more {
            match all.iter().find(|(s, _)| *s == shape) {
                Some((_, there)) => same.extend(there.iter().copied().zip(args)),
                None => all.push((shape, args)),
            }
        }
        let node = &mut self.f.nodes[a as usize];
        node.mixed = true;
        node.kinds = all;
        if node.shape == Shape::Unknown {
            (node.shape, node.args) = (from.shape, from.args);
        }
        for (x, y) in same {
            self.same(x, y);
        }
    }

    /// Values that are compared: of the same type, but not the same containers.
    fn alike(&mut self, a: Ty, b: Ty) {
        self.alike_within(a, b, &mut Vec::new());
    }

    /// `around`: the containers that the two are parts of. One can hold others of its own type.
    fn alike_within(&mut self, a: Ty, b: Ty, around: &mut Vec<(u32, u32)>) {
        let pair = (self.root(a.node), self.root(b.node));
        if pair.0 == pair.1 || around.contains(&pair) {
            return;
        }
        let (x, y) = (self.node(a).clone(), self.node(b).clone());
        if x.shape != y.shape
            || x.args.is_empty()
            || x.args.len() != y.args.len()
            || matches!(x.shape, Shape::Fn | Shape::Class(_))
        {
            self.unify(a.node, b.node);
            return;
        }
        around.push(pair);
        for (x, y) in x.args.iter().zip(&y.args) {
            // What can be missing in one is an `Option` in the other as well.
            self.edge(x.null, y.null);
            self.edge(y.null, x.null);
            self.alike_within(*x, *y, around);
        }
        around.pop();
    }

    /// A set that is looked for among others is one of their kind.
    fn sought(&mut self, among: Ty, set: Ty) {
        let Some(of) = self.node(among).args.first().copied() else { return };
        if self.node(of).shape == Shape::Set && self.node(set).shape == Shape::Set {
            self.unify(of.node, set.node);
        }
    }

    /// Two places that hold the same: what is in one can be in the other.
    fn same(&mut self, a: Ty, b: Ty) {
        self.unify(a.node, b.node);
        self.edge(a.null, b.null);
        self.edge(b.null, a.null);
        self.edge(a.dynamic, b.dynamic);
        self.edge(b.dynamic, a.dynamic);
        self.edge(a.wide, b.wide);
        self.edge(b.wide, a.wide);
        self.edge(a.frozen, b.frozen);
        self.edge(b.frozen, a.frozen);
        self.edge(a.open, b.open);
        self.edge(b.open, a.open);
    }

    /// A value goes from one place to another.
    fn flow(&mut self, from: Ty, to: Ty) {
        self.unify(to.node, from.node);
        self.edge(from.null, to.null);
        self.edge(from.dynamic, to.dynamic);
        self.edge(from.wide, to.wide);
        self.edge(from.frozen, to.frozen);
        self.edge(from.open, to.open);
    }

    /// An array goes where nothing changes or keeps it: only what is in it is the same.
    fn lend(&mut self, place: crate::lent::Place, from: Ty, to: Ty) {
        let (a, b) = (self.arg(from, 0), self.arg(to, 0));
        self.same(a, b);
        self.edge(from.null, to.null);
        self.edge(from.dynamic, to.dynamic);
        self.edge(from.wide, to.wide);
        self.edge(from.frozen, to.frozen);
        self.edge(from.open, to.open);
        self.f.lent.push((place, to.node, from.node));
    }

    /// An element goes into a queue, which may turn out to be one that takes no `null`.
    fn put(&mut self, from: Ty, to: Ty, queue: Ty) {
        let there = Ty { null: 0, ..from };
        self.flow(there, to);
        self.puts.push((from.null, to.null, queue));
    }

    /// A value goes into a container.
    fn keep(&mut self, from: Ty, to: Ty) {
        self.flow(Ty { null: 0, ..from }, to);
        self.kept.push((from.null, to.null));
        if let Some(why) = &mut self.why {
            why.leads(from.null, to.null, &self.method, self.line);
        }
    }

    /// What was looked up and found missing would only be noticed once something takes it out of the
    /// container again, if nothing ever asks whether it is there. It is as well to need it at once:
    /// `found.push(units[&id])`. A `null` that the program itself puts anywhere stays one.
    fn kept(&mut self) {
        let kept = std::mem::take(&mut self.kept);
        let count = self.f.on.len();
        let mut back: Vec<Vec<Q>> = vec![Vec::new(); count];
        let mut on: Vec<Vec<Q>> = vec![Vec::new(); count];
        for (from, to) in &kept {
            on[*from as usize].push(*to);
            back[*to as usize].push(*from);
        }
        for (from, all) in self.f.edges.iter().enumerate() {
            // Whatever the program asks then, a loop has read through it before.
            let handed = all.iter().filter(|to| !self.walked.contains(&(from as Q, **to)));
            handed.for_each(|to| back[*to as usize].push(from as Q));
        }
        let reached = |start: Vec<Q>, next: &dyn Fn(Q) -> Vec<Q>| {
            let mut seen = vec![false; count];
            let mut work = start;
            while let Some(q) = work.pop() {
                if !std::mem::replace(&mut seen[q as usize], true) {
                    work.extend(next(q));
                }
            }
            seen
        };
        let edges = &self.f.edges;
        let given: Vec<Q> = (0..count as Q).filter(|q| self.f.on[*q as usize]).collect();
        let given = reached(given, &|q| [&edges[q as usize][..], &on[q as usize]].concat());
        let asked = reached(std::mem::take(&mut self.asked), &|q| back[q as usize].clone());
        if let Some(why) = &mut self.why {
            let next = |q: Q| [&edges[q as usize][..], &on[q as usize]].concat();
            let only_asked = |q: &Q| !given[*q as usize] && asked[*q as usize];
            why.keeps(kept.iter().map(|k| k.1).filter(only_asked), &next);
        }
        for (from, to) in kept {
            if given[to as usize] || asked[to as usize] {
                self.edge(from, to);
            }
        }
        for q in std::mem::take(&mut self.sought) {
            self.mark(q);
        }
    }

    /// The elements of a container go into another one. Of one that is made only for that, they are
    /// made as the other wants them.
    fn copied(&mut self, source: &Expr, from: Ty, to: Ty) {
        let only = matches!(&source.kind, ExprKind::Items(_))
            || matches!(&source.kind, ExprKind::Op(n, _) if matches!(n.as_str(), "list.of" | "set.of" | "array.to_list" | "map.of"));
        if only { self.same(from, to) } else { self.flow(from, to) }
    }

    /// A read of a place.
    fn view(&mut self, t: Ty) -> Ty {
        let out = self.ty(t.node);
        self.edge(t.null, out.null);
        self.edge(t.dynamic, out.dynamic);
        self.edge(t.wide, out.wide);
        self.edge(t.frozen, out.frozen);
        self.edge(t.open, out.open);
        out
    }

    fn missing(&mut self, t: Ty) -> Ty {
        let out = self.view(t);
        self.sought.push(out.null);
        out
    }

    /// Where the element goes that `e` finds: its result `r` itself, or what is in that.
    fn chosen(&mut self, r: Ty, e: &Expr) -> Ty {
        if matches!(e.ty, Type::Opt(_)) { self.arg(r, 0) } else { r }
    }

    /// The value where it is known to be there.
    fn present(&mut self, t: Ty) -> Ty {
        let out = self.ty(t.node);
        self.edge(t.dynamic, out.dynamic);
        self.edge(t.wide, out.wide);
        self.edge(t.frozen, out.frozen);
        self.edge(t.open, out.open);
        out
    }

    fn text(&mut self) -> Ty {
        let t = self.new(Shape::Str, vec![]);
        self.mark(t.dynamic);
        t
    }

    fn arguments(&mut self, target: &MethodKey, args: &[Ty]) {
        let Some(m) = self.p.methods.get(target) else { return };
        for (i, (p, a)) in m.params.iter().zip(args).enumerate() {
            let to = self.f.locals[&(target.clone(), p.name.clone())];
            let demanded = self.there.demanded.contains(&(target.clone(), i));
            let from = if demanded { self.present(*a) } else { *a };
            let arrays = [from, to].iter().all(|t| *self.f.shape(*t) == Shape::Array);
            if arrays && self.lent.contains(&(target.clone(), i)) {
                self.lend((target.clone(), i), from, to);
            } else {
                self.flow(from, to);
            }
        }
    }

    fn call(&mut self, function: Ty, args: &[Ty]) -> Ty {
        let n = self.args(function).len();
        if n == 0 {
            return self.new(Shape::Unknown, vec![]);
        }
        for (i, a) in args.iter().enumerate().take(n - 1) {
            let to = self.arg(function, i);
            self.flow(*a, to);
        }
        let ret = self.arg(function, n - 1);
        self.view(ret)
    }

    /// The local has got the value of `e`: whether that is there is known where it is made.
    fn holds(&mut self, name: &str, e: &Expr) {
        let there = match &e.kind {
            ExprKind::New { .. }
            | ExprKind::Str(_)
            | ExprKind::NewArray(_)
            | ExprKind::Items(_)
            | ExprKind::Concat(_)
            | ExprKind::This
            | ExprKind::Enum { .. } => true,
            ExprKind::Local(n) => self.known.contains_key(n),
            ExprKind::Op(op, _) => op.ends_with(".new"),
            ExprKind::Cast(inner) => inner.ty.is_prim(),
            _ => self.there.sure.contains(&e.id) || self.there.values.contains(&e.id),
        };
        if there && !e.ty.is_prim() {
            self.known.insert(name.to_string(), Known::Shown);
        } else {
            self.known.remove(name);
        }
    }

    fn learn(&mut self, names: impl IntoIterator<Item = String>) {
        self.known.extend(names.into_iter().map(|n| (n, Known::Shown)));
    }

    /// Nothing is known any more of the locals that these can assign.
    fn forget(&mut self, parts: &[&Expr]) {
        let mut gone = HashSet::new();
        for e in parts {
            walk_expr(
                e,
                &mut |e| {
                    if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                        && let ExprKind::Local(n) = &target.kind
                    {
                        gone.insert(n.as_str());
                    }
                },
                &mut |_| {},
            );
        }
        self.known.retain(|n, _| !gone.contains(n.as_str()));
    }

    /// After `target.name`, the local `target` is there: the program would have failed.
    fn read_through(&mut self, e: &Expr) {
        let through = |e: &Expr| -> Option<String> {
            match &e.kind {
                ExprKind::Field { obj: of, .. } | ExprKind::Index { array: of, .. } => local(of),
                _ => None,
            }
        };
        let mut names: Vec<String> = Vec::new();
        match &e.kind {
            ExprKind::Field { .. } | ExprKind::Index { .. } => names.extend(through(e)),
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                names.extend(through(target))
            }
            ExprKind::Call { recv, args, .. } => {
                names.extend(recv.as_deref().and_then(local));
                let to = if self.there.demanded.is_empty() { Vec::new() } else { targets(self.p, e) };
                let needs = |i: usize| {
                    !to.is_empty() && to.iter().all(|t| self.there.demanded.contains(&(t.clone(), i)))
                };
                names
                    .extend(args.iter().enumerate().filter(|(i, _)| needs(*i)).filter_map(|(_, a)| local(a)));
            }
            ExprKind::Op(op, args) if reads_through(op) => names.extend(args.first().and_then(local)),
            _ => {}
        }
        names.retain(|n| !self.known.contains_key(n));
        if names.is_empty() {
            return;
        }
        self.known.extend(names.into_iter().map(|n| (n, Known::Read)));
        if !matches!(e.kind, ExprKind::Field { .. }) {
            self.forget(&[e]);
        }
    }

    // ---- statements; each gives whether the code after it is never reached

    fn stmts(&mut self, body: &[Stmt]) -> bool {
        let mut ends = false;
        for s in body {
            ends |= self.stmt(s);
        }
        ends
    }

    fn scope(&mut self, body: &[Stmt], known: &[String]) -> bool {
        let before = self.known.clone();
        self.learn(known.iter().cloned());
        let ends = self.stmts(body);
        // What the body assigned is not known after it either.
        self.known = before.into_iter().filter(|(n, _)| !crate::specialize::assigns(body, n)).collect();
        ends
    }

    fn declare(&mut self, name: &str, ty: &Type) -> Ty {
        let t = self.fresh(ty);
        self.f.locals.insert((self.method.clone(), name.to_string()), t);
        t
    }

    fn stmt(&mut self, s: &Stmt) -> bool {
        match &s.kind {
            StmtKind::Let { name, ty, init } => {
                let to = self.declare(name, ty);
                if let Some(e) = init {
                    let from = self.expr(e);
                    let sure = self.there.turns.contains(&e.id)
                        || self.there.locals.contains(&(self.method.clone(), name.clone()));
                    self.flow(if sure { Ty { null: 0, ..from } } else { from }, to);
                    self.holds(name, e);
                }
                false
            }
            StmtKind::Expr(e) => {
                self.expr(e);
                matches!(&e.kind, ExprKind::Op(name, _) if name == "sys.exit")
            }
            StmtKind::If { c, t, e } => {
                self.expr(c);
                let before = self.known.clone();
                self.learn(narrows(c, true));
                let ends = self.stmts(t);
                let there = std::mem::replace(&mut self.known, before);
                self.learn(narrows(c, false));
                let otherwise = self.stmts(e);
                if otherwise && !ends {
                    self.known = there;
                } else if !ends {
                    // What holds on both ways.
                    self.known.retain(|n, how| match there.get(n) {
                        Some(Known::Read) => {
                            *how = Known::Read;
                            true
                        }
                        other => other.is_some(),
                    });
                }
                ends && otherwise && !e.is_empty()
            }
            StmtKind::Loop { cond, update, body, after, .. } => {
                let names: Vec<String> = self.known.keys().cloned().collect();
                for n in names {
                    let one = Stmt { line: 0, kind: s.kind.clone() };
                    if crate::specialize::assigns(std::slice::from_ref(&one), &n) {
                        self.known.remove(&n);
                    }
                }
                let mut inside = Vec::new();
                if let Some(c) = cond {
                    let before = after.then(|| self.known.clone());
                    self.expr(c);
                    // Only what is asked first is known in the body.
                    match before {
                        Some(before) => self.known = before,
                        None => inside = narrows(c, true),
                    }
                }
                self.scope(body, &inside);
                // The steps run where the test held and the body has not changed what it showed.
                inside.retain(|n| !crate::specialize::assigns(body, n));
                self.scope(update, &inside);
                if let Some(c) = cond
                    && !breaks(body)
                {
                    self.learn(narrows(c, false));
                }
                cond.is_none() && !breaks(body)
            }
            StmtKind::Each { name, ty, over, body, .. } => {
                let list = self.expr(over);
                let to = self.declare(name, ty);
                let from = self.arg(list, 0);
                self.flow(from, to);
                if self.there.walked.contains(&(self.method.clone(), name.clone())) {
                    self.walked.insert((from.null, to.null));
                }
                match self.order_free(body) {
                    Some(into) => {
                        for n in into {
                            let made = self.f.locals[&(self.method.clone(), n.to_string())];
                            self.order_follows(over, made);
                        }
                    }
                    None => {
                        self.node(list).ordered = true;
                        self.order_of_views(over);
                    }
                }
                // The loop goes on over what the array was, and sees what is written there before.
                if let ExprKind::Local(n) = &over.kind
                    && matches!(over.ty, Type::Array(_))
                    && crate::specialize::assigns(body, n)
                    && sets_part(body, n)
                {
                    let what = "a loop over an array that it both changes and replaces".to_string();
                    self.refuse(what.clone(), what, over.line);
                }
                self.known.retain(|n, _| !crate::specialize::assigns(body, n));
                self.scope(body, &[]);
                false
            }
            StmtKind::Return(e) => {
                if let Some(e) = e {
                    let from = self.expr(e);
                    if let Some(to) = self.returns.last().copied() {
                        self.flow(from, to);
                    }
                }
                true
            }
            StmtKind::Yield(e) => {
                let from = self.expr(e);
                if let Some(to) = self.yields.last().copied() {
                    self.flow(from, to);
                }
                true
            }
            StmtKind::Throw(e) => {
                self.expr(e);
                true
            }
            StmtKind::Break(_) | StmtKind::Continue(_) => true,
            StmtKind::Block(b) => {
                self.letters.extend(crate::positions::letters(b).map(|l| l.step));
                self.stmts(b)
            }
            StmtKind::Labeled { body, .. } => {
                self.scope(body, &[]);
                false
            }
            StmtKind::Try { resources, body, catches, last } => {
                for r in resources {
                    let to = self.declare(&r.name, &r.ty);
                    let from = self.expr(&r.init);
                    self.flow(from, to);
                    self.expr(&r.close);
                }
                let mut ends = self.scope(body, &[]);
                for c in catches {
                    self.declare(&c.name, &c.ty);
                    ends &= self.scope(&c.body, &[]);
                }
                self.scope(last, &[]) || ends
            }
            StmtKind::Construct { on, args, .. } => {
                let args: Vec<Ty> = args.iter().map(|a| self.expr(a)).collect();
                if let Type::Class(c, _) = on {
                    let _ = c;
                    let class = self.method.0.clone();
                    self.exception(&class, &args);
                }
                false
            }
            StmtKind::Fields => false,
        }
    }

    /// An exception of the class is made with these arguments: the message, the cause.
    fn exception(&mut self, class: &str, args: &[Ty]) {
        let message = self.f.messages[class];
        match args.first() {
            Some(a) if *self.f.shape(*a) == Shape::Str => self.flow(*a, message),
            Some(_) => self.mark(message.dynamic),
            None => self.mark(message.null),
        }
    }

    // ---- expressions

    fn expr(&mut self, e: &Expr) -> Ty {
        if e.line > 0 {
            self.line = e.line;
        }
        let mut t = self.typed(e);
        let parts = !matches!(e.ty, Type::Class(..) | Type::Boxed(_)) && !e.ty.parts().is_empty();
        let place = matches!(e.kind, ExprKind::Local(_) | ExprKind::Field { .. });
        if parts && place && self.f.nodes[t.node as usize].args.is_empty() {
            // A place for values of any kind, where a test has said that this one has parts.
            let own = self.fresh(&e.ty);
            self.unify(t.node, own.node);
            t.node = own.node;
        }
        self.f.exprs[e.id as usize] = Some(t);
        self.read_through(e);
        match &e.kind {
            _ if !self.there.values.contains(&e.id) => t,
            // What a map or a queue holds can be a missing value in its place.
            ExprKind::Op(name, args)
                if matches!(name.as_str(), "map.get" | "map.known" | "map.remove")
                    || name.starts_with("deque.p") && !name.starts_with("deque.push") =>
            {
                let held = self.arg(self.f.of(&args[0]), usize::from(name.starts_with("map.")));
                let held = self.view(held);
                if name == "map.get" {
                    self.f.exprs[e.id as usize] = Some(held);
                }
                held
            }
            _ => self.present(t),
        }
    }

    fn typed(&mut self, e: &Expr) -> Ty {
        match &e.kind {
            ExprKind::Null => {
                let t = self.fresh(&e.ty);
                self.mark(t.null);
                t
            }
            ExprKind::Bool(_) | ExprKind::Int(_) | ExprKind::Float(_) => self.fresh(&e.ty),
            ExprKind::Char(_) | ExprKind::Str(_) => {
                let t = self.fresh(&e.ty);
                if matches!(e.kind, ExprKind::Char(c) if c >= 128)
                    || matches!(&e.kind, ExprKind::Str(s) if !s.is_ascii())
                {
                    self.mark(t.wide);
                }
                self.f.paired |= matches!(&e.kind, ExprKind::Str(s) if s.chars().any(|c| c > '\u{ffff}'));
                t
            }
            ExprKind::Local(n) => {
                let Some(t) = self.f.locals.get(&(self.method.clone(), n.clone())).copied() else {
                    let what = format!("the local {n} is not declared");
                    self.refuse(format!("{what} (in {} {})", self.method.0, self.method.1), what, e.line);
                    return self.fresh(&e.ty);
                };
                match self.known.get(n) {
                    Some(Known::Shown) => {
                        self.f.narrowed.insert(e.id);
                        self.present(t)
                    }
                    Some(Known::Read) => {
                        if e.id != 0 && !e.ty.is_prim() {
                            self.there.values.insert(e.id);
                        }
                        self.view(t)
                    }
                    None => self.view(t),
                }
            }
            ExprKind::This | ExprKind::Enum { .. } => self.fresh(&e.ty),
            ExprKind::Field { obj, class, name } => {
                self.expr(obj);
                match self.f.fields.get(&(class.clone(), name.clone())).copied() {
                    Some(t) => self.view(t),
                    None => {
                        let what = format!("{class} has no field {name}");
                        self.refuse(what.clone(), what, e.line);
                        self.fresh(&e.ty)
                    }
                }
            }
            ExprKind::Static { class, name } => {
                let known = self.f.statics.get(&(class.clone(), name.clone())).copied();
                self.view(known.unwrap_or_else(|| panic!("no static {name} in {class}")))
            }
            ExprKind::Index { array, index } => {
                let a = self.expr(array);
                self.expr(index);
                let t = self.arg(a, 0);
                self.view(t)
            }
            ExprKind::Assign { target, value } => {
                let from = self.expr(value);
                let to = self.place(target);
                let sure = self.there.turns.contains(&value.id);
                match &target.kind {
                    _ if sure => self.flow(Ty { null: 0, ..from }, to),
                    ExprKind::Index { .. } => self.keep(from, to),
                    _ => self.flow(from, to),
                }
                if let ExprKind::Local(n) = &target.kind {
                    self.holds(n, value);
                }
                if let ExprKind::Index { array, .. } = &target.kind {
                    let a = self.f.of(array);
                    self.write(array, a);
                }
                self.view(from)
            }
            ExprKind::Update { target, value, .. } => {
                let t = self.expr(target);
                self.expr(value);
                if target.ty == Type::Char && !self.letters.contains(&e.id) {
                    self.mark(t.wide);
                }
                if let ExprKind::Index { array, .. } = &target.kind {
                    let a = self.f.of(array);
                    self.write(array, a);
                }
                self.present(t)
            }
            ExprKind::Unary { e: inner, .. } => {
                self.expr(inner);
                self.fresh(&e.ty)
            }
            ExprKind::Binary { op, l, r } => {
                let (a, b) = (self.expr(l), self.expr(r));
                if matches!(op, BinOp::Eq | BinOp::Ne) {
                    if matches!(l.kind, ExprKind::Null) || matches!(r.kind, ExprKind::Null) {
                        self.ask(a.null);
                        self.ask(b.null);
                        self.unify(a.node, b.node);
                    } else {
                        for t in [a, b] {
                            if let Shape::Class(c) = self.f.shape(t).clone() {
                                self.f.identity.insert(c);
                            }
                            self.node(t).told_apart = true;
                        }
                    }
                }
                self.fresh(&e.ty)
            }
            ExprKind::Logic { and, l, r } => {
                self.expr(l);
                let before = self.known.clone();
                self.learn(narrows(l, *and));
                self.expr(r);
                self.known = before;
                self.forget(&[r]);
                self.fresh(&e.ty)
            }
            // The test goes first: a resource that is missing is not closed.
            ExprKind::Op(op, args) if op == "close" && args.len() == 2 => {
                self.expr(&args[1]);
                let before = self.known.clone();
                self.learn(narrows(&args[1], true));
                self.expr(&args[0]);
                self.known = before;
                self.forget(&[&args[0]]);
                self.fresh(&e.ty)
            }
            ExprKind::Cond { c, t, e: other } => {
                self.expr(c);
                let before = self.known.clone();
                self.learn(narrows(c, true));
                let a = self.expr(t);
                self.known = before.clone();
                self.learn(narrows(c, false));
                let b = self.expr(other);
                self.known = before;
                self.forget(&[t, other]);
                let out = self.fresh(&e.ty);
                for (side, from) in [(t, a), (other, b)] {
                    let sure = self.there.turns.contains(&side.id);
                    self.flow(if sure { Ty { null: 0, ..from } } else { from }, out);
                }
                out
            }
            ExprKind::Cast(inner) => {
                let from = self.expr(inner);
                let to = self.fresh(&e.ty);
                let prim = |s: &Shape| matches!(s, Shape::Prim(_));
                if prim(self.f.shape(from)) && prim(self.f.shape(to)) {
                    if e.ty == Type::Char {
                        if inner.ty == Type::Char {
                            self.edge(from.wide, to.wide)
                        } else {
                            self.mark(to.wide)
                        }
                    }
                    if matches!(e.ty, Type::Boxed(_)) && matches!(inner.ty, Type::Boxed(_)) {
                        self.edge(from.null, to.null);
                    }
                    return to;
                }
                self.unify(from.node, to.node);
                self.edge(from.dynamic, to.dynamic);
                self.edge(from.wide, to.wide);
                if !e.ty.is_prim() {
                    self.edge(from.null, to.null);
                }
                to
            }
            ExprKind::Is { e: inner, .. } => {
                self.expr(inner);
                self.fresh(&Type::Bool)
            }
            ExprKind::Call { class, method, recv, args, direct, .. } => {
                if let Some(r) = recv {
                    self.expr(r);
                }
                let args: Vec<Ty> = args.iter().map(|a| self.expr(a)).collect();
                let out = self.fresh(&e.ty);
                let targets = if *direct {
                    vec![class.clone()]
                } else {
                    self.p.targets(class, method).into_iter().map(|(_, owner)| owner).collect()
                };
                for owner in targets {
                    let key = (owner, method.clone());
                    self.arguments(&key, &args);
                    if let Some(ret) = self.f.returns.get(&key).copied() {
                        self.flow(ret, out);
                    }
                }
                out
            }
            ExprKind::New { ctor, args } => {
                let args: Vec<Ty> = args.iter().map(|a| self.expr(a)).collect();
                if let Type::Class(c, _) = &e.ty {
                    if ctor == "library" {
                        self.exception(c, &args);
                    } else {
                        self.arguments(&(c.clone(), ctor.clone()), &args);
                    }
                }
                self.fresh(&e.ty)
            }
            ExprKind::Lambda { params, body, .. } => {
                let mut tys: Vec<Ty> = params.iter().map(|p| self.declare(&p.name, &p.ty)).collect();
                let ret = match &e.ty {
                    Type::Fn(_, r) => self.fresh(r),
                    _ => self.fresh(&Type::Any),
                };
                self.returns.push(ret);
                let yields = std::mem::take(&mut self.yields);
                let known = self.known.clone();
                self.stmts(body);
                self.known = known;
                self.known.retain(|n, _| !crate::specialize::assigns(body, n));
                self.yields = yields;
                self.returns.pop();
                tys.push(ret);
                self.new(Shape::Fn, tys)
            }
            ExprKind::Concat(parts) => {
                let out = self.text();
                for p in parts {
                    let t = self.expr(p);
                    self.shown(p);
                    self.widen(t, out);
                }
                out
            }
            ExprKind::Match { subject, arms } => {
                let on = self.expr(subject);
                let out = self.fresh(&e.ty);
                self.yields.push(out);
                let before = self.known.clone();
                let has_null = arms.iter().any(|a| a.pats.iter().any(|p| matches!(p, Pat::Null)));
                for a in arms {
                    self.known = before.clone();
                    if let (ExprKind::Local(n), false) = (&subject.kind, has_null) {
                        self.known.insert(n.clone(), Known::Shown);
                    }
                    for p in &a.pats {
                        self.pattern(p, on);
                    }
                    if let Some(g) = &a.guard {
                        self.expr(g);
                    }
                    self.stmts(&a.body);
                }
                self.known = before;
                self.known.retain(|n, _| !arms.iter().any(|a| crate::specialize::assigns(&a.body, n)));
                self.yields.pop();
                out
            }
            ExprKind::NewArray(dims) => {
                for d in dims {
                    self.expr(d);
                }
                let out = self.fresh(&e.ty);
                // The elements of the innermost array made are missing until they are set.
                let mut at = out;
                for _ in 1..dims.len() {
                    at = self.arg(at, 0);
                }
                let element = self.arg(at, 0);
                let mut of = &e.ty;
                while let Type::Array(inner) = of {
                    of = inner;
                }
                let none = matches!(dims[0].kind, ExprKind::Int(0));
                let shape = self.f.shape(element);
                if !none && *shape == Shape::Unknown {
                    self.made.push(element);
                } else if !none && (!matches!(shape, Shape::Prim(_)) || matches!(of, Type::Boxed(_))) {
                    self.mark(element.null);
                }
                out
            }
            ExprKind::Items(items) => {
                let out = self.fresh(&e.ty);
                let element = self.arg(out, 0);
                for i in items {
                    let t = self.expr(i);
                    self.keep(t, element);
                }
                out
            }
            // What a `try` closes is tested first, and none of it has happened yet where the body runs.
            ExprKind::Op(name, args) if name == "close" => {
                let known = self.known.clone();
                args.iter().rev().for_each(|a| _ = self.expr(a));
                self.known = known;
                self.fresh(&e.ty)
            }
            ExprKind::Op(name, args) => {
                let sources = self.leave_order(e, name, args);
                // Values of any types side by side, each for itself.
                let loose = matches!(name.as_str(), "str.format" | "out.printf" | "err.printf" | "hash_all");
                let mut parts = Vec::new();
                let mut tys: Vec<Ty> = Vec::new();
                for a in args {
                    if let (true, ExprKind::Items(items)) = (loose, &a.kind) {
                        for i in items {
                            parts.push(self.expr(i));
                        }
                        let t = self.fresh(&a.ty);
                        self.f.exprs[a.id as usize] = Some(t);
                        tys.push(t);
                    } else {
                        tys.push(self.expr(a));
                    }
                }
                // Containers hold what they get, and all else can look at it.
                let holds =
                    ["list.", "deque.", "map.", "set.", "array.", "heap.", "stream.", "iter.", "each."];
                let looks = !holds.iter().any(|k| name.starts_with(k));
                if looks
                    && !matches!(name.as_str(), "len" | "is_empty" | "has" | "stream" | "iter" | "add_all")
                {
                    tys.iter().for_each(|t| self.ask(t.null));
                }
                let out = self.operation(e, name, args, &tys);
                if matches!(name.as_str(), "is_null" | "non_null_test")
                    && let Some(tested) = self.node(out).args.first().copied()
                {
                    self.ask(tested.null);
                }
                for s in sources {
                    // A number or a truth has no order to give away.
                    if matches!(e.ty, Type::Set(_)) {
                        self.order_follows(s, out);
                    }
                }
                if name.contains("new")
                    || name.contains(".copy")
                    || name.contains("to_array")
                    || matches!(name.as_str(), "stream.collect" | "list.copies" | "list.sub")
                {
                    self.mark(out.open);
                }
                tys.extend(parts);
                for t in &tys {
                    self.widen(*t, out);
                }
                if name.starts_with("sb.") && !tys.is_empty() {
                    let to = tys[0];
                    for t in &tys[1..] {
                        self.widen(*t, to);
                    }
                }
                // A text of numbers that stand for characters.
                if name == "str.from_range" {
                    let of = self.arg(tys[0], 0);
                    if *self.f.shape(of) != Shape::Prim(Type::Char) {
                        self.mark(out.wide);
                    }
                }
                if name.starts_with("input.next") {
                    self.mark(out.wide);
                }
                // The failure says what it could not read.
                if name.ends_with(".parse")
                    && let Some(from) = tys.first().filter(|t| *self.f.shape(**t) == Shape::Str).copied()
                {
                    let number = "java.lang.NumberFormatException";
                    let told: Vec<Q> = self
                        .f
                        .messages
                        .iter()
                        .filter(|(k, _)| self.p.extends(number, k))
                        .map(|m| m.1.wide)
                        .collect();
                    told.into_iter().for_each(|to| self.edge(from.wide, to));
                }
                out
            }
        }
    }

    /// What a text or a character made from the value at `from` can hold, the one at `to` can.
    fn widen(&mut self, from: Ty, to: Ty) {
        let mut sources = Vec::new();
        self.wides(from, true, 0, &mut sources);
        let mut targets = Vec::new();
        self.wides(to, false, 0, &mut targets);
        for a in &sources {
            for b in &targets {
                self.edge(*a, *b);
            }
        }
    }

    fn wides(&mut self, t: Ty, objects: bool, depth: u32, out: &mut Vec<Q>) {
        let n = self.node(t).clone();
        match &n.shape {
            Shape::Prim(Type::Char) | Shape::Str => out.push(t.wide),
            Shape::Prim(_) | Shape::Void | Shape::Random | Shape::Input | Shape::Lines | Shape::Lib(_) => {}
            Shape::Class(c) if objects => {
                // Its text.
                for (_, owner) in self.p.targets(c, "toString/0") {
                    out.extend(self.f.returns.get(&(owner, "toString/0".to_string())).map(|t| t.wide));
                }
                out.extend(self.f.messages.get(c).map(|t| t.wide));
            }
            Shape::Class(_) => {}
            Shape::Fn => {
                if let Some(ret) = n.args.last()
                    && depth < 4
                {
                    self.wides(*ret, objects, depth + 1, out);
                }
            }
            _ if depth < 4 => {
                out.push(t.wide);
                for a in &n.args {
                    self.wides(*a, objects, depth + 1, out);
                }
            }
            _ => {}
        }
    }

    /// A place that is written: the type of what it holds.
    fn place(&mut self, target: &Expr) -> Ty {
        let t = match &target.kind {
            ExprKind::Local(n) => self.f.locals[&(self.method.clone(), n.clone())],
            ExprKind::Field { obj, class, name } => {
                self.expr(obj);
                match self.f.fields.get(&(class.clone(), name.clone())) {
                    Some(t) => *t,
                    None => self.fresh(&target.ty),
                }
            }
            ExprKind::Static { class, name } => self.f.statics[&(class.clone(), name.clone())],
            ExprKind::Index { array, index } => {
                let a = self.expr(array);
                self.expr(index);
                self.arg(a, 0)
            }
            ExprKind::Op(name, args) if name == crate::guards::LOCK || name == crate::guards::READ => {
                let of = self.expr(&args[0]);
                self.arg(of, 0)
            }
            _ => self.expr(target),
        };
        self.f.exprs[target.id as usize] = Some(t);
        t
    }

    fn pattern(&mut self, p: &Pat, on: Ty) {
        match p {
            Pat::Const(e) => {
                let t = self.expr(e);
                self.unify(on.node, t.node);
            }
            Pat::Type { class, bind } => {
                let t = self.fresh(class);
                self.unify(on.node, t.node);
                if let Some(n) = bind {
                    let t = self.present(on);
                    self.f.locals.insert((self.method.clone(), n.clone()), t);
                }
            }
            Pat::Record { class, fields, subs } => {
                let t = self.fresh(class);
                self.unify(on.node, t.node);
                let Type::Class(c, _) = class else { return };
                for (name, sub) in fields.iter().zip(subs) {
                    let field = self.f.fields[&(c.clone(), name.clone())];
                    match sub {
                        Pat::Type { bind: Some(n), .. } => {
                            let t = self.view(field);
                            self.f.locals.insert((self.method.clone(), n.clone()), t);
                        }
                        other => self.pattern(other, field),
                    }
                }
            }
            Pat::Default | Pat::Null => {}
        }
    }

    /// A value is written as text: a map or a set in it shows its order.
    fn shown(&mut self, e: &Expr) {
        let t = self.f.of(e);
        self.show(t, 0);
        self.order_of_views(e);
    }

    fn show(&mut self, t: Ty, depth: u32) {
        self.ask(t.null);
        let n = self.node(t);
        n.ordered = true;
        if depth < 6 {
            for a in n.args.clone() {
                self.show(a, depth + 1);
            }
        }
    }

    /// What is kept of the keys of a map, or of its values, is in the order of the map.
    fn keep_views(&mut self) {
        let mut left = std::mem::take(&mut self.views);
        loop {
            let (seen, rest): (Vec<_>, _) = left.into_iter().partition(|(view, _)| self.node(*view).ordered);
            if seen.is_empty() {
                return;
            }
            for (view, map) in seen {
                self.node(map).ordered = true;
                let made = self.node(map).made.clone();
                if self.node(view).shape == Shape::Set {
                    self.node(view).made.extend(made);
                }
            }
            left = rest;
        }
    }

    /// The order of `m.keys()` is the order of `m`.
    fn order_of_views(&mut self, e: &Expr) {
        if let ExprKind::Op(name, args) = &e.kind
            && orders::views(name)
        {
            let t = self.f.of(&args[0]);
            self.node(t).ordered = true;
            self.order_of_views(&args[0]);
        }
    }

    fn made(&mut self, t: Ty, made: Made) -> Ty {
        self.node(t).made.insert(made);
        t
    }

    fn write(&mut self, on: &Expr, t: Ty) {
        self.node(t).written = true;
        self.writes.push((on.id, t.node));
    }

    fn operation(&mut self, e: &Expr, name: &str, args: &[Expr], t: &[Ty]) -> Ty {
        let out = |s: &mut Self| s.fresh(&e.ty);
        let kind = |n: &str| match n.rsplit('_').next() {
            Some("hash" | "concurrent") => Made::Hash,
            Some("linked") => Made::Linked,
            Some("identity") => Made::Identity,
            _ => Made::Tree,
        };
        match name {
            // ---- what any container has
            "len" | "is_empty" | "is_null" | "non_null_test" | "done" | "each.index" => out(self),
            "clear" => {
                self.write(&args[0], t[0]);
                out(self)
            }
            "has" => {
                self.sought(t[0], t[1]);
                out(self)
            }
            "has_all" => out(self),
            "add_all" | "map.put_all" | "remove_all" | "retain_all" => {
                self.write(&args[0], t[0]);
                if name.ends_with("_all") && !matches!(name, "remove_all" | "retain_all") {
                    for i in 0..self.node(t[0]).args.len() {
                        let (from, to) = (self.arg(t[1], i), self.arg(t[0], i));
                        self.flow(from, to);
                    }
                    self.node(t[1]).ordered = true;
                    self.order_of_views(&args[1]);
                }
                out(self)
            }
            "remove_if" => {
                self.write(&args[0], t[0]);
                let a = self.arg(t[0], 0);
                self.call(t[1], &[a]);
                out(self)
            }
            crate::guards::NEW => {
                let r = out(self);
                let to = self.arg(r, 0);
                self.flow(t[0], to);
                r
            }
            crate::guards::LOCK | crate::guards::OPEN | crate::guards::READ => {
                let of = self.arg(t[0], 0);
                self.view(of)
            }
            "atomic.update" | "atomic.updated" => {
                let r = out(self);
                self.call(t[1], &[r]);
                r
            }
            "task.spawn" => {
                let r = out(self);
                let made = self.call(t[0], &[]);
                let to = self.arg(r, 0);
                self.flow(made, to);
                r
            }
            "task.join" => {
                let of = self.arg(t[0], 0);
                self.view(of)
            }
            crate::forks::TWO => {
                let r = out(self);
                for (i, f) in t.iter().enumerate() {
                    let made = self.call(*f, &[]);
                    if e.ty != Type::Void {
                        let to = self.arg(r, i);
                        self.flow(made, to);
                    }
                }
                r
            }
            "task.join_all" => {
                let r = out(self);
                let of = self.arg(t[0], 0);
                let (from, to) = (self.arg(of, 0), self.arg(r, 0));
                self.flow(from, to);
                r
            }
            "for_each" | "iter.for_each" | "stream.for_each" => {
                let a = self.arg(t[0], 0);
                self.call(t[1], &[a]);
                self.node(t[0]).ordered = true;
                self.order_of_views(&args[0]);
                out(self)
            }
            "to_array"
            | "stream.to_array"
            | "array.to_list"
            | "stream.to_frozen_list"
            | "list.reversed"
            | "array.clone" => {
                let r = out(self);
                let (from, to) = (self.arg(t[0], 0), self.arg(r, 0));
                self.copied(&args[0], from, to);
                self.node(t[0]).ordered = true;
                self.order_of_views(&args[0]);
                if matches!(name, "stream.to_frozen_list" | "array.to_list") {
                    self.freeze(r);
                    self.node(r).settable = name == "array.to_list";
                }
                r
            }
            "stream" | "array.stream" | "iter" | "deque.iter_back" | "stream.iter" => {
                let r = out(self);
                let (from, to) = (self.arg(t[0], 0), self.arg(r, 0));
                if name == "iter" {
                    // What `set` puts there is then in the list.
                    self.same(from, to);
                } else {
                    self.flow(from, to);
                }
                if !self.any_order.contains(&e.id) {
                    self.node(t[0]).ordered = true;
                    self.order_of_views(&args[0]);
                }
                r
            }
            // ---- lists, arrays, queues
            "list.new" | "deque.new" | "sb.new" | "list.sized" | "array.empty" | crate::made::PLACE => {
                out(self)
            }
            "heap.new" => {
                let r = out(self);
                self.made(r, Made::Heap)
            }
            "heap.new_by" => {
                let r = out(self);
                let a = self.arg(r, 0);
                self.call(t[0], &[a, a]);
                self.node(r).by = true;
                self.made(r, Made::Heap)
            }
            "list.copy" | "deque.copy" | "heap.copy" | "list.frozen_copy" | "set.frozen_copy" => {
                let r = out(self);
                let (from, to) = (self.arg(t[0], 0), self.arg(r, 0));
                self.copied(&args[0], from, to);
                if name != "set.frozen_copy" {
                    self.node(t[0]).ordered = true;
                    self.order_of_views(&args[0]);
                }
                if name == "heap.copy" {
                    self.made(r, Made::Heap);
                }
                if name == "set.frozen_copy" {
                    self.made(r, Made::Hash);
                }
                if name.contains("frozen") {
                    self.freeze(r);
                }
                r
            }
            crate::spent::MOVED => t[0],
            "list.view" => {
                let from = t[0];
                let never = self.q();
                let r = self.view(Ty { open: never, ..from });
                self.freeze(r);
                r
            }
            "list.of" | "set.of" => {
                let r = out(self);
                let to = self.arg(r, 0);
                if let [Expr { kind: ExprKind::Items(_), .. }] = args {
                    let from = self.arg(t[0], 0);
                    self.flow(from, to);
                } else {
                    for a in t {
                        self.keep(*a, to);
                    }
                }
                if name == "set.of" {
                    self.made(r, Made::Hash);
                }
                self.freeze(r);
                r
            }
            "list.copies" => {
                let r = out(self);
                let to = self.arg(r, 0);
                self.flow(t[1], to);
                r
            }
            "list.push" | "array.push" | "list.push_first" | "deque.push_front" | "deque.push_back"
            | "deque.offer" | "deque.offer_front" | "list.push_value" | "set.add" => {
                if name == "array.push" {
                    self.f.growing.push(t[0].node);
                }
                self.write(&args[0], t[0]);
                let to = self.arg(t[0], 0);
                if name.starts_with("deque") {
                    self.put(t[1], to, t[0]);
                } else {
                    self.keep(t[1], to);
                }
                out(self)
            }
            "list.push_all" => {
                self.write(&args[0], t[0]);
                let (from, to) = (self.arg(t[1], 0), self.arg(t[0], 0));
                self.flow(from, to);
                out(self)
            }
            "list.insert_all" => {
                self.write(&args[0], t[0]);
                let (from, to) = (self.arg(t[2], 0), self.arg(t[0], 0));
                self.flow(from, to);
                self.node(t[2]).ordered = true;
                self.order_of_views(&args[2]);
                out(self)
            }
            "list.insert" | "list.set" => {
                self.write(&args[0], t[0]);
                let to = self.arg(t[0], 0);
                self.keep(t[2], to);
                if name == "list.set" { self.view(to) } else { out(self) }
            }
            "array.fill" | "list.fill" => {
                self.write(&args[0], t[0]);
                let to = self.arg(t[0], 0);
                self.flow(t[1], to);
                out(self)
            }
            "array.fill_range" => {
                self.write(&args[0], t[0]);
                let to = self.arg(t[0], 0);
                self.flow(t[3], to);
                out(self)
            }
            "list.get" | "list.first" | "list.last" | "deque.first" | "deque.last" | "set.first"
            | "set.last" => {
                let a = self.arg(t[0], 0);
                if name.starts_with("set") {
                    self.node(t[0]).ordered = true;
                }
                self.view(a)
            }
            "list.max" | "list.min" => {
                let a = self.arg(t[0], 0);
                self.present(a)
            }
            "list.max_by" | "list.min_by" => {
                let a = self.arg(t[0], 0);
                self.call(t[1], &[a, a]);
                self.present(a)
            }
            "list.remove_at" | "list.swap_remove" | "list.remove_first" | "list.remove_last"
            | "deque.pop_front" | "deque.pop_back" => {
                self.write(&args[0], t[0]);
                let a = self.arg(t[0], 0);
                self.view(a)
            }
            "deque.poll_front" | "deque.poll_back" | "set.poll_first" | "set.poll_last" => {
                self.write(&args[0], t[0]);
                let a = self.arg(t[0], 0);
                self.missing(a)
            }
            "deque.peek_front" | "deque.peek_back" | "set.floor" | "set.ceiling" | "set.higher"
            | "set.lower" => {
                let a = self.arg(t[0], 0);
                self.missing(a)
            }
            "list.remove" | "deque.remove" | "set.remove" => {
                self.write(&args[0], t[0]);
                self.sought(t[0], t[1]);
                out(self)
            }
            "list.index_of" | "list.last_index_of" | "list.frequency" => out(self),
            _ if crate::missing::searches(name) => {
                let found = out(self);
                self.missing(found)
            }
            "list.binary_search" | "list.binary_search_by" | "list.binary_search_range" => {
                let a = self.arg(t[0], 0);
                match t.get(2).filter(|_| name == "list.binary_search_by") {
                    Some(by) => _ = self.call(*by, &[a, a]),
                    None => self.node(a).ordered = true,
                }
                out(self)
            }
            "list.sort" | "array.sort_by" => {
                self.write(&args[0], t[0]);
                let a = self.arg(t[0], 0);
                if !matches!(args[1].kind, ExprKind::Null) {
                    self.call(t[1], &[a, a]);
                }
                out(self)
            }
            "array.sort_range_by" => {
                self.write(&args[0], t[0]);
                let a = self.arg(t[0], 0);
                if !matches!(args[3].kind, ExprKind::Null) {
                    self.call(t[3], &[a, a]);
                }
                out(self)
            }
            "list.sort_natural" | "list.reverse" | "list.swap" | "array.sort" | "array.sort_range"
            | "list.shuffle" | "list.reserve" | "list.trim" | "list.rotate" => {
                self.write(&args[0], t[0]);
                out(self)
            }
            "list.replace_all" => {
                self.write(&args[0], t[0]);
                let a = self.arg(t[0], 0);
                let r = self.call(t[1], &[a]);
                self.flow(r, a);
                out(self)
            }
            "list.sub" | "array.copy_range" => {
                let r = out(self);
                let (from, to) = (self.arg(t[0], 0), self.arg(r, 0));
                self.flow(from, to);
                r
            }
            "array.copy_of" => {
                let r = out(self);
                let (from, to) = (self.arg(t[0], 0), self.arg(r, 0));
                self.flow(from, to);
                if !matches!(self.f.shape(to), Shape::Prim(_)) && !no_longer(&args[0], &args[1]) {
                    self.mark(to.null);
                }
                r
            }
            "array.copy" => {
                self.write(&args[2], t[2]);
                let (from, to) = (self.arg(t[0], 0), self.arg(t[2], 0));
                self.flow(from, to);
                out(self)
            }
            // ---- maps
            "map.new_hash" | "map.new_concurrent" | "map.new_linked" | "map.new_tree" | "set.new_hash"
            | "set.new_linked" | "set.new_tree" => {
                let r = out(self);
                self.made(r, kind(name))
            }
            "map.new_identity" | "set.new_identity" => {
                let r = out(self);
                let key = self.arg(r, 0);
                if let Shape::Class(c) = self.f.shape(key).clone() {
                    self.f.identity.insert(c);
                }
                self.made(r, Made::Identity)
            }
            "map.new_tree_by" | "set.new_tree_by" => {
                let r = out(self);
                let a = self.arg(r, 0);
                self.call(t[0], &[a, a]);
                self.node(r).by = true;
                self.made(r, Made::Tree)
            }
            "map.copy_hash"
            | "map.copy_concurrent"
            | "map.copy_linked"
            | "map.copy_tree"
            | "set.copy_hash"
            | "set.copy_linked"
            | "set.copy_tree"
            | "map.frozen_copy" => {
                let r = out(self);
                for i in 0..self.node(r).args.len() {
                    let (from, to) = (self.arg(t[0], i), self.arg(r, i));
                    self.copied(&args[0], from, to);
                }
                if name.ends_with("linked") {
                    self.node(t[0]).ordered = true;
                    self.order_of_views(&args[0]);
                }
                if name == "map.frozen_copy" {
                    self.freeze(r);
                    return self.made(r, Made::Hash);
                }
                self.made(r, kind(name))
            }
            "map.of" => {
                let r = out(self);
                let items: Vec<Ty> = match args.first().map(|a| &a.kind) {
                    Some(ExprKind::Items(items)) => items.iter().map(|i| self.f.of(i)).collect(),
                    _ => t.to_vec(),
                };
                for (i, a) in items.iter().enumerate() {
                    let to = self.arg(r, i % 2);
                    self.flow(*a, to);
                }
                self.freeze(r);
                self.made(r, Made::Hash)
            }
            "map.has_value" => out(self),
            "map.has" => {
                self.sought(t[0], t[1]);
                out(self)
            }
            "map.get" | "map.known" | "map.remove" => {
                self.sought(t[0], t[1]);
                if name == "map.remove" {
                    self.write(&args[0], t[0]);
                }
                let v = self.arg(t[0], 1);
                self.missing(v)
            }
            "map.get_or" => {
                let v = self.arg(t[0], 1);
                let r = self.view(v);
                self.flow(t[2], r);
                r
            }
            "map.put" | "map.put_if_absent" => {
                self.write(&args[0], t[0]);
                let (k, v) = (self.arg(t[0], 0), self.arg(t[0], 1));
                self.keep(t[1], k);
                self.keep(t[2], v);
                self.missing(v)
            }
            "map.compute_if_absent" => {
                self.write(&args[0], t[0]);
                let (k, v) = (self.arg(t[0], 0), self.arg(t[0], 1));
                self.flow(t[1], k);
                let made = self.call(t[2], &[k]);
                self.flow(made, v);
                self.view(v)
            }
            "map.compute_if_present" | "map.compute" => {
                self.write(&args[0], t[0]);
                let (k, v) = (self.arg(t[0], 0), self.arg(t[0], 1));
                self.flow(t[1], k);
                let old = if name == "map.compute" { self.missing(v) } else { self.present(v) };
                let made = self.call(t[2], &[k, old]);
                self.unify(made.node, v.node);
                self.edge(made.dynamic, v.dynamic);
                self.edge(made.wide, v.wide);
                self.missing(v)
            }
            "map.merge" => {
                self.write(&args[0], t[0]);
                let (k, v) = (self.arg(t[0], 0), self.arg(t[0], 1));
                self.flow(t[1], k);
                self.flow(t[2], v);
                let old = self.present(v);
                let made = self.call(t[3], &[old, old]);
                self.flow(made, v);
                self.view(v)
            }
            "map.replace_all" => {
                self.write(&args[0], t[0]);
                let (k, v) = (self.arg(t[0], 0), self.arg(t[0], 1));
                let made = self.call(t[1], &[k, v]);
                self.flow(made, v);
                out(self)
            }
            "map.keys" | "map.values" => {
                let r = out(self);
                let from = self.arg(t[0], usize::from(name == "map.values"));
                let to = self.arg(r, 0);
                self.flow(from, to);
                self.views.push((r, t[0]));
                r
            }
            "map.entries" => {
                let r = out(self);
                self.views.push((r, t[0]));
                let entry = self.arg(r, 0);
                for i in 0..2 {
                    let (from, to) = (self.arg(t[0], i), self.arg(entry, i));
                    self.same(from, to);
                }
                r
            }
            "map.remove_if" => {
                self.write(&args[0], t[0]);
                let (k, v) = (self.arg(t[0], 0), self.arg(t[0], 1));
                self.call(t[1], &[k, v]);
                out(self)
            }
            "map.for_each" => {
                let (k, v) = (self.arg(t[0], 0), self.arg(t[0], 1));
                self.call(t[1], &[k, v]);
                self.node(t[0]).ordered = true;
                out(self)
            }
            "map.first_key" | "map.last_key" => {
                let k = self.arg(t[0], 0);
                self.view(k)
            }
            "map.floor_key" | "map.ceiling_key" | "map.higher_key" | "map.lower_key" => {
                let k = self.arg(t[0], 0);
                self.missing(k)
            }
            "map.first_entry" | "map.last_entry" | "map.floor_entry" | "map.ceiling_entry"
            | "map.lower_entry" | "map.higher_entry" | "map.poll_first" | "map.poll_last" => {
                let r = out(self);
                for i in 0..2 {
                    let (from, to) = (self.arg(t[0], i), self.arg(r, i));
                    self.flow(from, to);
                }
                self.mark(r.null);
                r
            }
            "map.head" | "map.tail" | "map.range" | "set.head" | "set.tail" | "set.range" => {
                let r = self.view(t[0]);
                self.present(r)
            }
            "entry.key" => {
                let k = self.arg(t[0], 0);
                self.view(k)
            }
            "entry.value" => {
                let v = self.arg(t[0], 1);
                self.view(v)
            }
            "entry.new" => {
                let r = out(self);
                for (i, a) in t.iter().enumerate() {
                    let to = self.arg(r, i);
                    self.flow(*a, to);
                }
                r
            }
            "entry.set" => {
                let v = self.arg(t[0], 1);
                self.flow(t[1], v);
                self.view(v)
            }
            "set.all_of" | "set.enum_of" | "set.enum_rest" | "set.enum_range" => {
                let r = out(self);
                self.made(r, Made::Tree)
            }
            // ---- optional values
            "opt.none" | "opt.is_some" | "opt.is_none" => out(self),
            "opt.some" | "opt.of_nullable" => {
                let r = out(self);
                let to = self.arg(r, 0);
                let from = self.present(t[0]);
                self.flow(from, to);
                r
            }
            "opt.stream" => {
                let r = out(self);
                let (from, to) = (self.arg(t[0], 0), self.arg(r, 0));
                self.flow(from, to);
                r
            }
            "opt.get" | "opt.need" | "opt.or_else_throw" => {
                if t.len() > 1 {
                    self.call(t[1], &[]);
                }
                let a = self.arg(t[0], 0);
                self.present(a)
            }
            "opt.or_else" => {
                let a = self.arg(t[0], 0);
                let r = self.view(a);
                self.flow(t[1], r);
                r
            }
            "opt.or_else_get" => {
                let a = self.arg(t[0], 0);
                let r = self.view(a);
                let made = self.call(t[1], &[]);
                self.flow(made, r);
                r
            }
            "opt.or" => {
                let r = out(self);
                self.flow(t[0], r);
                let made = self.call(t[1], &[]);
                self.flow(made, r);
                r
            }
            "opt.map" | "opt.flat_map" => {
                let r = out(self);
                let a = self.arg(t[0], 0);
                let made = self.call(t[1], &[a]);
                if name == "opt.map" {
                    let to = self.arg(r, 0);
                    let made = self.present(made);
                    self.flow(made, to);
                } else {
                    self.flow(made, r);
                }
                r
            }
            "null.map" => {
                let there = self.present(t[0]);
                let made = self.call(t[1], &[there]);
                let r = self.view(made);
                self.edge(t[0].null, r.null);
                r
            }
            "opt.filter" => {
                let a = self.arg(t[0], 0);
                self.call(t[1], &[a]);
                self.view(t[0])
            }
            "opt.if_some" | "opt.if_some_or" => {
                let a = self.arg(t[0], 0);
                self.call(t[1], &[a]);
                out(self)
            }
            // ---- streams
            "stream.range" | "stream.range_closed" | "stream.sum" | "stream.count" | "stream.empty" => {
                out(self)
            }
            "stream.of_items" => {
                let r = out(self);
                let to = self.arg(r, 0);
                if let ExprKind::Items(_) = &args[0].kind {
                    let from = self.arg(t[0], 0);
                    self.flow(from, to);
                } else {
                    self.flow(t[0], to);
                }
                r
            }
            "stream.filter" | "stream.any" | "stream.all" | "stream.none" | "stream.peek"
            | "stream.take_while" | "stream.drop_while" => {
                let a = self.arg(t[0], 0);
                self.call(t[1], &[a]);
                if e.ty == Type::Bool { out(self) } else { self.view(t[0]) }
            }
            "stream.there" => {
                let r = out(self);
                let (from, to) = (self.arg(t[0], 0), self.arg(r, 0));
                let there = self.present(from);
                self.flow(there, to);
                r
            }
            "stream.map" => {
                let r = out(self);
                let a = self.arg(t[0], 0);
                let made = self.call(t[1], &[a]);
                let to = self.arg(r, 0);
                self.flow(made, to);
                r
            }
            "stream.flat_map" => {
                let a = self.arg(t[0], 0);
                self.call(t[1], &[a])
            }
            "stream.sorted" | "stream.distinct" | "stream.limit" | "stream.skip" | "stream.same" => {
                self.view(t[0])
            }
            "stream.sorted_by" => {
                let a = self.arg(t[0], 0);
                self.call(t[1], &[a, a]);
                self.view(t[0])
            }
            "stream.chain" => {
                self.unify(t[0].node, t[1].node);
                self.view(t[0])
            }
            "stream.to_f64" | "stream.to_i64" => out(self),
            "stream.iterate" => {
                let r = out(self);
                let to = self.arg(r, 0);
                self.flow(t[0], to);
                let made = self.call(t[1], &[to]);
                self.flow(made, to);
                r
            }
            "stream.generate" => {
                let r = out(self);
                let made = self.call(t[0], &[]);
                let to = self.arg(r, 0);
                self.flow(made, to);
                r
            }
            "stream.until_none" => {
                let r = out(self);
                let made = self.call(t[0], &[]);
                let there = self.present(made);
                let to = self.arg(r, 0);
                self.flow(there, to);
                r
            }
            "stream.fold" => {
                let a = self.arg(t[0], 0);
                let r = self.view(t[1]);
                let made = self.call(t[2], &[r, a]);
                self.flow(made, r);
                r
            }
            "stream.reduce" => {
                let r = out(self);
                let a = self.arg(t[0], 0);
                let to = self.arg(r, 0);
                self.flow(a, to);
                let made = self.call(t[1], &[a, a]);
                self.flow(made, to);
                r
            }
            "stream.first" | "stream.min" | "stream.max" | "stream.average" => {
                let r = out(self);
                if name != "stream.average" {
                    let (from, to) = (self.arg(t[0], 0), self.chosen(r, e));
                    self.flow(from, to);
                }
                r
            }
            "stream.min_by" | "stream.max_by" => {
                let r = out(self);
                let (a, to) = (self.arg(t[0], 0), self.chosen(r, e));
                self.call(t[1], &[a, a]);
                self.flow(a, to);
                r
            }
            "stream.collect" => {
                let a = self.arg(t[0], 0);
                self.collected(&args[1], a)
            }
            _ if name.starts_with("into.") => out(self),
            // ---- functions
            "call" => self.call(t[0], &t[1..]),
            "cmp.by" | "cmp.then" | "cmp.by_with" | "cmp.then_with" => {
                let r = out(self);
                let a = self.arg(r, 0);
                let b = self.arg(r, 1);
                self.same(a, b);
                if name.starts_with("cmp.then") {
                    self.call(t[0], &[a, a]);
                }
                let key = t.get(usize::from(name.starts_with("cmp.then"))).copied();
                if let Some(key) = key {
                    // `then` takes a key or another order.
                    if self.args(key).len() == 3 {
                        self.call(key, &[a, a]);
                    } else {
                        let k = self.call(key, &[a]);
                        if name.ends_with("with")
                            && let Some(order) = t.last().copied()
                        {
                            self.call(order, &[k, k]);
                        }
                    }
                }
                r
            }
            "cmp.reversed" | "cmp.nulls_first" | "cmp.nulls_last" => {
                let r = out(self);
                let a = self.arg(r, 0);
                let b = self.arg(r, 1);
                self.same(a, b);
                let there = self.present(a);
                if !matches!(args[0].kind, ExprKind::Null) {
                    self.call(t[0], &[if name == "cmp.reversed" { a } else { there }; 2]);
                }
                r
            }
            _ if name.starts_with("cmp.") => {
                let r = out(self);
                if t.is_empty() {
                    let (a, b) = (self.arg(r, 0), self.arg(r, 1));
                    self.same(a, b);
                }
                r
            }
            "fn.and_then" | "fn.compose" => {
                let r = out(self);
                let n = self.node(r).args.len();
                let (first, second) = if name == "fn.compose" { (t[1], t[0]) } else { (t[0], t[1]) };
                let params: Vec<Ty> = (0..n - 1).map(|i| self.arg(r, i)).collect();
                let middle = self.call(first, &params);
                let last = self.call(second, &[middle]);
                let to = self.arg(r, n - 1);
                self.flow(last, to);
                r
            }
            "fn.both" | "fn.and" | "fn.or" | "fn.not" => {
                for x in &t[1..] {
                    self.unify(t[0].node, x.node);
                }
                self.view(t[0])
            }
            "fn.max_by" | "fn.min_by" => {
                let r = out(self);
                let (a, b, to) = (self.arg(r, 0), self.arg(r, 1), self.arg(r, 2));
                self.same(a, b);
                self.same(a, to);
                self.call(t[0], &[a, b]);
                r
            }
            "fn.identity" => {
                let r = out(self);
                let (a, b) = (self.arg(r, 0), self.arg(r, 1));
                self.same(a, b);
                r
            }
            // ---- values
            "same_value" | "stream.iter_next" | "str.same" => {
                if matches!(self.f.shape(t[0]), Shape::Str) && !matches!(e.ty, Type::Str) {
                    return out(self);
                }
                self.view(t[0])
            }
            "non_null" => self.present(t[0]),
            "iter.next" => {
                let a = self.arg(t[0], 0);
                self.view(a)
            }
            "iter.set" => {
                let a = self.arg(t[0], 0);
                self.flow(t[1], a);
                out(self)
            }
            "text" | "sb.push" | "str.format" | "str.join" | "sb.insert" | "sb.from" | "out.println"
            | "out.print" | "out.printf" | "err.println" | "err.print" | "err.printf" | "array.text" => {
                for a in args {
                    self.shown(a);
                    if let ExprKind::Items(items) = &a.kind {
                        items.iter().for_each(|i| self.shown(i));
                    }
                }
                if name.starts_with("sb.") {
                    return if name == "sb.from" { out(self) } else { self.view(t[0]) };
                }
                let r = out(self);
                self.mark(r.dynamic);
                r
            }
            "enum.name" | "class.name" | "class.full_name" | "class.asked" => out(self),
            "enum.values" => out(self),
            "sys.env" | "input.line" | "lines.next" => {
                let r = out(self);
                self.mark(r.dynamic);
                self.mark(r.wide);
                self.missing(r)
            }
            "exc.message" => {
                let r = out(self);
                self.mark(r.dynamic);
                if let Shape::Class(c) = self.f.shape(t[0]).clone() {
                    let below: Vec<String> =
                        self.f.messages.keys().filter(|k| self.p.extends(k, &c)).cloned().collect();
                    for k in below {
                        let m = self.f.messages[&k];
                        self.edge(m.null, r.null);
                    }
                }
                r
            }
            "regex.new" | "regex.compile" => {
                self.f.fancy |= match &args[0].kind {
                    ExprKind::Str(s) => crate::patterns::Pattern::read(s).is_some_and(|p| p.fancy),
                    _ => crate::generate::regexes::keeps(&args[0]) || crate::patterns::around(self.p),
                };
                out(self)
            }
            // What a text can have in it, the pattern has to know, and what is found of the text.
            _ if name.starts_with("regex.") && t.len() > 1 => {
                let texts = self.arg(t[0], 0);
                self.edge(t[1].wide, texts.wide);
                let mut r = out(self);
                match name {
                    "regex.is_match" => {}
                    "regex.replace_all" if matches!(args[2].kind, ExprKind::Lambda { .. }) => {
                        let found = self.new(Shape::Lib("Captures".into()), vec![]);
                        self.edge(t[1].wide, found.wide);
                        let new = self.call(t[2], &[found]);
                        self.edge(t[1].wide, r.wide);
                        self.edge(new.wide, r.wide);
                        self.mark(r.dynamic);
                    }
                    "regex.each" | "regex.each_found" | "regex.stream" | "regex.stream_found"
                    | "regex.split" | "regex.split_limit" => {
                        let part = self.arg(r, 0);
                        self.edge(t[1].wide, part.wide);
                        self.mark(part.dynamic);
                    }
                    "regex.find" | "regex.captures" => {
                        self.edge(t[1].wide, r.wide);
                        r = self.missing(r);
                    }
                    _ => {
                        t[1..].iter().for_each(|from| self.edge(from.wide, r.wide));
                        self.mark(r.dynamic);
                    }
                }
                r
            }
            "sys.known" => {
                let r = out(self);
                self.mark(r.dynamic);
                r
            }
            "sys.property" => {
                let r = out(self);
                self.mark(r.dynamic);
                self.missing(r)
            }
            "found.text" | "match.text" | "match.maybe" => {
                let r = out(self);
                self.edge(t[0].wide, r.wide);
                self.mark(r.dynamic);
                if name == "match.maybe" { self.missing(r) } else { r }
            }
            "json.get" | "json.get_at" | "path.parent" | "path.root" => {
                let r = out(self);
                self.missing(r)
            }
            // A file of the program itself, or none of that name.
            "resource" => {
                let r = out(self);
                match &args[0].kind {
                    ExprKind::Str(name) if self.p.resources.contains_key(name) => r,
                    _ => self.missing(r),
                }
            }
            "json.str" => {
                let r = out(self);
                self.mark(r.dynamic);
                self.missing(r)
            }
            "exc.cause" => {
                let r = out(self);
                self.mark(r.null);
                r
            }
            "equals" | "array.equals" | "compare" => {
                let (a, b) = (self.f.shape(t[0]).clone(), self.f.shape(t[1]).clone());
                if a == Shape::Unknown || b == Shape::Unknown || a == b {
                    self.alike(t[0], t[1]);
                } else if matches!((a, b), (Shape::List, Shape::Deque) | (Shape::Deque, Shape::List)) {
                    self.alike(self.f.arg(t[0], 0), self.f.arg(t[1], 0));
                }
                out(self)
            }
            _ => {
                if let Some(r) = self.signed(e, name, args, t) {
                    return r;
                }
                let r = out(self);
                self.mark(r.dynamic);
                for a in self.node(r).args.clone() {
                    self.mark(a.dynamic);
                }
                if matches!(name, "sb.reverse" | "sb.push_range") {
                    return self.view(t[0]);
                }
                if name == "math.max" || name == "math.min" {
                    return r;
                }
                r
            }
        }
    }

    /// What collecting elements `a` with the collector `c` gives.
    fn collected(&mut self, c: &Expr, a: Ty) -> Ty {
        let ExprKind::Op(name, args) = &c.kind else {
            let place = self.p.place_in(&self.method, c.line);
            let what = "a collector that is not named where it is used".to_string();
            self.refuse(format!("{place}: {what}"), what, c.line);
            return self.fresh(&Type::Any);
        };
        let t: Vec<Ty> = args.iter().map(|x| self.f.of(x)).collect();
        let result = match &c.ty {
            Type::Collector(_, r) => self.fresh(r),
            _ => self.fresh(&Type::Any),
        };
        match name.as_str() {
            "into.list" | "into.set" => {
                let to = self.arg(result, 0);
                self.flow(a, to);
                if name == "into.set" {
                    self.made(result, Made::Hash);
                }
            }
            "into.text" => self.mark(result.dynamic),
            "into.groups" | "into.halves" => {
                let key = self.call(t[0], &[a]);
                let k = self.arg(result, 0);
                self.flow(key, k);
                let v = self.arg(result, 1);
                let inner = if t.len() > 1 { args.last() } else { None };
                match inner {
                    Some(inner) => {
                        let made = self.collected(inner, a);
                        self.flow(made, v);
                    }
                    None => {
                        let to = self.arg(v, 0);
                        self.flow(a, to);
                    }
                }
                if name == "into.halves" {
                    self.made(result, Made::Tree);
                } else if t.len() == 3 {
                    let made = self.call(t[1], &[]);
                    self.unify(result.node, made.node);
                } else {
                    self.made(result, Made::Hash);
                }
            }
            "into.map" => {
                for (i, f) in t.iter().take(2).enumerate() {
                    let made = self.call(*f, &[a]);
                    let to = self.arg(result, i);
                    self.flow(made, to);
                }
                if t.len() > 2 {
                    let v = self.arg(result, 1);
                    let made = self.call(t[2], &[v, v]);
                    self.flow(made, v);
                }
                if t.len() > 3 {
                    let made = self.call(t[3], &[]);
                    self.unify(result.node, made.node);
                } else {
                    self.made(result, Made::Hash);
                }
            }
            "into.linked_counts" => {
                let to = self.arg(result, 0);
                self.flow(a, to);
                self.made(result, Made::Linked);
            }
            "into.linked_map" => {
                for (i, f) in t.iter().take(2).enumerate() {
                    let made = self.call(*f, &[a]);
                    let to = self.arg(result, i);
                    self.flow(made, to);
                }
                self.made(result, Made::Linked);
            }
            "into.mapping" => {
                let made = self.call(t[0], &[a]);
                return self.collected(&args[1], made);
            }
            "into.then" => {
                let inner = self.collected(&args[0], a);
                self.f.exprs[args[0].id as usize] = Some(inner);
                let made = self.call(t[1], &[inner]);
                self.flow(made, result);
            }
            "into.filtering" => {
                self.call(t[0], &[a]);
                return self.collected(&args[1], a);
            }
            "into.fold" => {
                let one = if t.len() == 3 { self.call(t[1], &[a]) } else { a };
                self.flow(t[0], result);
                self.flow(one, result);
                let made = self.call(t[t.len() - 1], &[result, result]);
                self.flow(made, result);
            }
            "into.collection" => {
                let made = self.call(t[0], &[]);
                self.unify(result.node, made.node);
                let to = self.arg(result, 0);
                self.flow(a, to);
            }
            "into.sum" | "into.average" => {
                self.call(t[0], &[a]);
            }
            "into.min_by" | "into.max_by" => {
                self.call(t[0], &[a, a]);
                let to = self.arg(result, 0);
                self.flow(a, to);
            }
            _ => {}
        }
        result
    }
}

fn describe(s: &Shape) -> String {
    match s {
        Shape::Prim(t) => format!("{t:?}").to_lowercase(),
        Shape::Class(c) => c.clone(),
        other => format!("{other:?}").to_lowercase(),
    }
}

/// The locals that are not missing where `c` is `truth`.
pub fn narrows(c: &Expr, truth: bool) -> Vec<String> {
    match &c.kind {
        ExprKind::Binary { op: op @ (BinOp::Eq | BinOp::Ne), l, r } => match (&l.kind, &r.kind) {
            (ExprKind::Local(n), ExprKind::Null) | (ExprKind::Null, ExprKind::Local(n))
                if (*op == BinOp::Ne) == truth =>
            {
                vec![n.clone()]
            }
            _ => Vec::new(),
        },
        ExprKind::Is { e, .. } if truth => match &e.kind {
            ExprKind::Local(n) => vec![n.clone()],
            ExprKind::Assign { target, .. } => match &target.kind {
                ExprKind::Local(n) => vec![n.clone()],
                _ => Vec::new(),
            },
            _ => Vec::new(),
        },
        ExprKind::Logic { and, l, r } if *and == truth => {
            let mut out = narrows(l, truth);
            out.extend(narrows(r, truth));
            out
        }
        ExprKind::Unary { op: UnOp::Not, e } => narrows(e, !truth),
        _ => Vec::new(),
    }
}

/// Whether a `break` in a loop's body leaves the loop.
pub fn breaks(body: &[Stmt]) -> bool {
    body.iter().any(|s| match &s.kind {
        StmtKind::Break(_) => true,
        StmtKind::If { t, e, .. } => breaks(t) || breaks(e),
        StmtKind::Block(b) | StmtKind::Labeled { body: b, .. } => breaks(b),
        StmtKind::Try { body, catches, last, .. } => {
            breaks(body) || breaks(last) || catches.iter().any(|c| breaks(&c.body))
        }
        StmtKind::Loop { body, .. } | StmtKind::Each { body, .. } => labelled_breaks(body),
        StmtKind::Expr(Expr { kind: ExprKind::Match { arms, .. }, .. }) => {
            arms.iter().any(|a| breaks(&a.body))
        }
        _ => false,
    })
}

/// Whether `body` assigns an element of the local `name`.
fn sets_part(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    let mut look = |e: &Expr| {
        if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
            && let ExprKind::Index { array, .. } = &target.kind
        {
            found |= matches!(&array.kind, ExprKind::Local(n) if n == name);
        }
    };
    walk(body, &mut look, &mut |_| {});
    found
}

fn labelled_breaks(body: &[Stmt]) -> bool {
    let mut found = false;
    walk(body, &mut |_| {}, &mut |s| found |= matches!(&s.kind, StmtKind::Break(Some(_))));
    found
}

/// Whether a copy of the array with `n` elements has no more than the array has.
pub fn no_longer(array: &Expr, n: &Expr) -> bool {
    match &n.kind {
        ExprKind::Op(op, of) => op == "array.len" && crate::generate::same_place(&of[0], array),
        ExprKind::Binary { op: BinOp::Sub, l, r } => {
            matches!(r.kind, ExprKind::Int(0..)) && no_longer(array, l)
        }
        ExprKind::Int(0) => true,
        _ => false,
    }
}

/// Whether evaluating `e` does nothing but give its value, by its form alone.
pub fn pure(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Null
        | ExprKind::Bool(_)
        | ExprKind::Int(_)
        | ExprKind::Float(_)
        | ExprKind::Char(_)
        | ExprKind::Str(_)
        | ExprKind::Local(_)
        | ExprKind::This
        | ExprKind::Static { .. }
        | ExprKind::Enum { .. } => true,
        ExprKind::Field { obj, .. } => pure(obj),
        ExprKind::Binary { op, l, r } => {
            let fails = matches!(op, BinOp::Div | BinOp::Rem)
                && !matches!(e.ty, Type::F32 | Type::F64)
                && !matches!(r.kind, ExprKind::Int(n) if n != 0);
            !fails && pure(l) && pure(r)
        }
        ExprKind::Logic { l, r, .. } => pure(l) && pure(r),
        // A cast to a class that is still there can fail, but `(Class<T>) x.getClass()` is one.
        ExprKind::Cast(inner) => {
            let class = matches!(&inner.kind, ExprKind::Op(name, _) if name.starts_with("class"));
            (inner.ty.is_prim() || e.ty == Type::Any || class) && pure(inner)
        }
        ExprKind::Unary { e, .. } | ExprKind::Is { e, .. } => pure(e),
        ExprKind::Cond { c, t, e } => pure(c) && pure(t) && pure(e),
        // The program's own `equals` can do anything.
        ExprKind::Op(name, args) if name == "equals" => {
            args.iter().all(|a| matches!(a.ty, Type::Str | Type::Null) && pure(a))
        }
        ExprKind::Op(name, args) => {
            matches!(
                name.as_str(),
                "len"
                    | crate::guards::LOCK
                    | "map.known"
                    | "is_empty"
                    | "array.len"
                    | "str.len"
                    | "entry.key"
                    | "entry.value"
                    | "tuple.get"
                    | "str.is_empty"
                    | "enum.ordinal"
                    | "math.abs"
                    | "math.min"
                    | "math.max"
                    | "class_of"
                    | "class.asked"
            ) && args.iter().all(pure)
        }
        _ => false,
    }
}

/// Whether the expression makes a new container with nothing in it.
pub fn fresh_empty(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Op(name, args) => {
            name.ends_with(".new") && args.is_empty() || name.ends_with(".of") && args.is_empty()
        }
        ExprKind::Items(items) => items.is_empty(),
        _ => false,
    }
}

/// Whether `e` names the local `n`, and only once.
pub fn mentions_once(e: &Expr, n: &str) -> bool {
    let mut count = 0;
    crate::ir::walk_expr(
        e,
        &mut |x| count += usize::from(matches!(&x.kind, ExprKind::Local(m) if m == n)),
        &mut |_| {},
    );
    count == 1
}
