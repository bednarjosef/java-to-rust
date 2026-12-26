//! What a method fills or puts together before it gives it away, and what nothing changes afterwards:
//! `List<Statement> body = new ArrayList<>(); while (..) body.add(..); return new Block(body);`, or
//! `Complex sum = new Complex(); sum.real = ..; return sum;`. From then on such a list or object is as
//! good as one that is never written: a copy of it cannot be told from it, and the objects that hold
//! it are values. A method that gets it and does not keep it can ask it, or change it on.
//!
//! The rows of a table and the containers in an object count as well, as long as the table or the
//! object is what they are reached through, and nothing else holds them: none is ever put into a
//! place that already was in another.

use crate::infer::{Facts, Shape, Ty};
use crate::ir::*;
use crate::specialize::{Closed, MethodKey};
use hashbrown::{HashMap, HashSet};

/// The object that a method runs on, among its parameters.
const THIS: usize = usize::MAX;

/// The parameters that a method does not keep, and what it does with them.
type Lent<'a> = HashMap<(&'a MethodKey, usize), Loan<'a>>;

/// What a method does with a parameter: the changes that it makes to it itself and to the containers
/// in it, whether it gives something in it to somebody else, and the parameters of other methods
/// that it hands it to, or a container in it, which is there.
#[derive(Default)]
struct Loan<'a> {
    changed: HashSet<ExprId>,
    inside: HashSet<ExprId>,
    shows: bool,
    onto: Vec<(&'a MethodKey, usize, Option<Way<'a>>)>,
}

/// The way to a container in what has a name: the name, the containers on the way by their nodes, and
/// the class of the object that it starts with.
#[derive(Clone)]
struct Way<'a> {
    name: &'a str,
    nodes: Vec<u32>,
    class: Option<&'a str>,
    /// It is the object that the constructor makes.
    made: bool,
}

/// What a change goes through to what it changes.
#[derive(Default)]
struct Through<'a> {
    nodes: HashSet<u32>,
    classes: HashSet<&'a str>,
    /// Those whose objects are changed after they are made.
    begun: HashSet<&'a str>,
}

impl<'a> Through<'a> {
    fn add(&mut self, way: &Way<'a>) {
        self.nodes.extend(&way.nodes);
        self.classes.extend(way.class);
        self.begun.extend(way.class.filter(|_| !way.made));
    }
}

/// What `find` finds.
#[derive(Default)]
pub struct Settled {
    /// The containers, by their nodes.
    pub nodes: HashSet<u32>,
    /// The fields that something gives another value while nobody else has the object: the places as
    /// they are written there.
    pub fields: HashSet<ExprId>,
    /// The classes whose objects get containers filled after they are made.
    pub begun: HashSet<String>,
}

/// `writes` are all changes of containers: the expression that is changed, and its node.
pub fn find(p: &Closed, f: &Facts, writes: &[(ExprId, u32)]) -> Settled {
    let written: HashSet<ExprId> = writes.iter().map(|(e, _)| *e).collect();
    let known = Known { p, f, written: &written, functions: functions(p) };
    let mut through = HashMap::new();
    let lent = lent(&known, &mut through);
    let gives = gives(&known, &lent);
    let mut out = Out { through, ..Out::default() };
    let mut leads = Leads { p, f, known: HashMap::new() };
    for (k, m) in &p.methods {
        let Some(body) = &m.body else { continue };
        let mut walk = Walk::new(&known, &lent, &gives);
        let own = m.params.iter().enumerate().filter(|(i, _)| lent.contains_key(&(k, *i)));
        walk.own = own.map(|(_, q)| q.name.as_str()).collect();
        if lent.contains_key(&(k, THIS)) {
            walk.own.insert("this");
        } else if m.kind == MethodKind::Ctor {
            walk.lives.insert("this", Life::default());
        }
        walk.makes = m.kind == MethodKind::Ctor;
        walk.stmts(body, Around::default());
        out.take(f, walk);
    }
    let mut walk = Walk::new(&known, &lent, &gives);
    let mut place = |e| {
        walk.expr(e, Around::default());
        walk.store(e);
    };
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(&mut place);
    p.classes.values().flat_map(|c| &c.constants).flat_map(|k| &k.args).for_each(place);
    out.take(f, walk);
    // What the library calls, it calls whenever it likes.
    for k in p.methods.keys().filter(|k| known.functions.contains(k.1.as_str())).chain(p.unsaid()) {
        if let Some(loan) = lent.get(&(k, THIS)) {
            out.bad.extend(loan.changed.iter().chain(&loan.inside));
        }
    }
    let mut nodes: HashSet<u32> = writes.iter().map(|(_, n)| f.root(*n)).collect();
    for (e, n) in writes {
        if !out.settles(*e, &mut leads) {
            nodes.remove(&f.root(*n));
        }
    }
    let fields = out.good.iter().filter(|e| !written.contains(*e) && out.settles(**e, &mut leads));
    let fields = fields.copied().collect();
    let begun = out.through.values().flat_map(|t| &t.begun).map(|c| c.to_string()).collect();
    Settled { nodes, fields, begun }
}

/// What all methods come to.
#[derive(Default)]
struct Out<'a> {
    good: HashSet<ExprId>,
    bad: HashSet<ExprId>,
    through: HashMap<ExprId, Through<'a>>,
    /// Those that more than one place can hold.
    twice: HashSet<u32>,
}

impl<'a> Out<'a> {
    fn take(&mut self, f: &Facts, walk: Walk<'a, '_>) {
        self.bad.extend(walk.bad);
        self.twice.extend(walk.twice);
        for (e, way) in &walk.through {
            self.through.entry(*e).or_default().add(way);
        }
        for life in walk.lives.into_values().chain(walk.before) {
            for (e, way) in life.through.iter().filter(|_| !life.whole) {
                self.through.entry(*e).or_default().add(way);
            }
            let own = life.settles(&life.own, &[&life.own]);
            if own { &mut self.good } else { &mut self.bad }.extend(&life.own.changed);
            let inside = life.settles(&life.inside, &[&life.own, &life.inside]);
            if inside { &mut self.good } else { &mut self.bad }.extend(&life.inside.changed);
            if let Some(ty) = life.ty.filter(|_| !life.moves()) {
                hold(f, ty, &mut self.twice);
            }
        }
    }

    fn settles(&self, e: ExprId, leads: &mut Leads<'a>) -> bool {
        let through = |t: &Through<'a>| {
            t.nodes.is_disjoint(&self.twice) && !t.classes.iter().any(|c| leads.to_its_own(c))
        };
        self.good.contains(&e) && !self.bad.contains(&e) && self.through.get(&e).is_none_or(through)
    }
}

/// Which objects lead to others of their class: a copy of one takes all of those with it.
struct Leads<'a> {
    p: &'a Closed,
    f: &'a Facts,
    known: HashMap<&'a str, bool>,
}

impl<'a> Leads<'a> {
    fn to_its_own(&mut self, class: &'a str) -> bool {
        if let Some(known) = self.known.get(class) {
            return *known;
        }
        let mut seen = HashSet::new();
        let mut work = self.next(class);
        while let Some(c) = work.pop() {
            if seen.insert(c) {
                work.extend(self.next(c));
            }
        }
        let own = seen.iter().any(|c| self.p.extends(c, class) || self.p.extends(class, c));
        self.known.insert(class, own);
        own
    }

    /// The classes of what the fields of an object hold.
    fn next(&self, class: &'a str) -> Vec<&'a str> {
        fn add<'a>(f: &'a Facts, t: Ty, depth: u32, out: &mut Vec<&'a str>) {
            match f.shape(t) {
                Shape::Class(c) => out.push(c),
                _ if depth < 8 => f.node(t).args.iter().for_each(|a| add(f, *a, depth + 1, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for c in self.p.made(class).map(String::as_str).chain(self.p.all_supers(class)) {
            for x in self.p.classes.get(c).into_iter().flat_map(|c| &c.fields) {
                if let Some(t) = self.f.fields.get(&(c.to_string(), x.name.clone())) {
                    add(self.f, *t, 0, &mut out);
                }
            }
        }
        out
    }
}

/// Adds the containers that a value of the type leads to.
fn hold(f: &Facts, t: Ty, out: &mut HashSet<u32>) {
    let node = f.node(t);
    if matches!(node.shape, Shape::Opt | Shape::Entry | Shape::Iter | Shape::Stream)
        || is_container(&node.shape) && out.insert(f.root(t.node))
    {
        node.args.iter().for_each(|a| hold(f, *a, out));
    }
}

/// What is known from the start.
struct Known<'a> {
    p: &'a Closed,
    f: &'a Facts,
    written: &'a HashSet<ExprId>,
    /// The methods of interfaces that functions stand for.
    functions: HashSet<&'a str>,
}

/// The methods of interfaces that functions stand for.
fn functions<'a>(p: &'a Closed) -> HashSet<&'a str> {
    let mut out = HashSet::new();
    let mut see = |e: &'a Expr| {
        if let ExprKind::Lambda { method: Some(m), .. } = &e.kind {
            out.insert(m.as_str());
        }
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    p.statics.iter().filter_map(|s| s.init.as_ref()).for_each(|e| walk_expr(e, &mut see, &mut |_| {}));
    let constants = p.classes.values().flat_map(|c| &c.constants);
    constants.flat_map(|k| &k.args).for_each(|e| walk_expr(e, &mut see, &mut |_| {}));
    out
}

/// The parameters that their methods only ask and change, and hand to other such methods. `through`
/// gets what the changes there go through.
fn lent<'a>(known: &'a Known<'a>, through: &mut HashMap<ExprId, Through<'a>>) -> Lent<'a> {
    let mut out: Lent = HashMap::new();
    for (key, m) in &known.p.methods {
        let Some(body) = &m.body else { continue };
        let (none, nobody) = (HashMap::new(), HashSet::new());
        let mut walk = Walk::new(known, &none, &nobody);
        for (i, q) in m.params.iter().enumerate() {
            let ty = known.f.locals.get(&(key.clone(), q.name.clone()));
            if ty.is_some_and(|t| {
                is_container(known.f.shape(*t)) || matches!(known.f.shape(*t), Shape::Class(_))
            }) {
                walk.params.insert(&q.name, (i, Loan::default(), false));
            }
        }
        if matches!(m.kind, MethodKind::Ctor | MethodKind::Instance) {
            walk.params.insert("this", (THIS, Loan::default(), false));
        }
        if walk.params.is_empty() {
            continue;
        }
        walk.makes = m.kind == MethodKind::Ctor;
        walk.stmts(body, Around::default());
        for (e, way) in walk.through.iter().filter(|(_, way)| walk.params.contains_key(way.name)) {
            through.entry(*e).or_default().add(way);
        }
        let kept = walk.params.into_values().filter(|(_, _, kept)| !kept);
        out.extend(kept.map(|(i, loan, _)| ((key, i), loan)));
    }
    // What a method hands on is kept if the other method keeps it, and shown if that shows it.
    loop {
        let shows: HashMap<_, bool> = out.iter().map(|(k, loan)| (*k, loan.shows)).collect();
        let mut more = false;
        out.retain(|_, loan| {
            let mut lent = true;
            for (k, i, way) in &loan.onto {
                let there = shows.get(&(*k, *i));
                lent &= there.is_some() || way.is_some();
                more |= there != Some(&false) && !std::mem::replace(&mut loan.shows, true);
            }
            lent
        });
        if out.len() == shows.len() && !more {
            break;
        }
    }
    // What the other methods change there is changed here.
    loop {
        let mut more = Vec::new();
        for (key, loan) in &out {
            let (mut own, mut inside): (Vec<ExprId>, Vec<ExprId>) = Default::default();
            for (k, i, way) in &loan.onto {
                let Some(theirs) = out.get(&(*k, *i)) else { continue };
                if way.is_none() { &mut own } else { &mut inside }.extend(&theirs.changed);
                inside.extend(&theirs.inside);
            }
            own.retain(|e| !loan.changed.contains(e));
            inside.retain(|e| !loan.inside.contains(e));
            if !own.is_empty() || !inside.is_empty() {
                more.push((*key, own, inside));
            }
        }
        if more.is_empty() {
            break;
        }
        for (key, own, inside) in more {
            let loan = out.get_mut(&key).expect("a parameter");
            loan.changed.extend(own);
            loan.inside.extend(inside);
        }
    }
    for loan in out.values() {
        for (k, i, way) in &loan.onto {
            if let (Some(way), Some(theirs)) = (way, out.get(&(*k, *i))) {
                for e in theirs.changed.iter().chain(&theirs.inside) {
                    through.entry(*e).or_default().add(way);
                }
            }
        }
    }
    out
}

/// The methods that give something that nobody else has: a new one, or what another such method gives.
fn gives<'a>(known: &'a Known<'a>, lent: &Lent<'a>) -> HashSet<&'a MethodKey> {
    let mut out = HashSet::new();
    let gives = |m: &&MethodKey| {
        let t = known.f.returns.get(*m);
        t.is_some_and(|t| is_container(known.f.shape(*t)) || matches!(known.f.shape(*t), Shape::Class(_)))
    };
    let mut left: Vec<&MethodKey> = known.p.methods.keys().filter(gives).collect();
    for _ in 0..3 {
        let mut new = Vec::new();
        left.retain(|k| {
            let body = known.p.methods[*k].body.as_deref().unwrap_or_default();
            let mut walk = Walk::new(known, lent, &out);
            walk.returned = Some(!body.is_empty());
            walk.stmts(body, Around::default());
            let all = walk.returned == Some(true)
                && walk.lives.values().chain(&walk.before).all(|l| {
                    let leaves = l.own.given.iter().filter(|g| g.around.leaves).count();
                    leaves == 0 || leaves == l.own.given.len()
                });
            if all {
                new.push(*k);
            }
            !all
        });
        if new.is_empty() {
            break;
        }
        out.extend(new);
    }
    out
}

fn is_container(shape: &Shape) -> bool {
    matches!(shape, Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Map)
}

/// What is around an expression.
#[derive(Clone, Copy, Default)]
struct Around {
    /// It is what a `return` gives, and nothing of the method runs after that.
    leaves: bool,
    /// A `return` here does not end the method: it has a `finally` around it, or is a lambda's.
    stays: bool,
    /// It is in a lambda, which runs who knows when.
    late: bool,
}

struct Use {
    at: usize,
    loops: Vec<usize>,
    around: Around,
}

/// What happens to a local that starts with something new.
#[derive(Default)]
struct Life<'a> {
    loops: usize,
    ty: Option<Ty>,
    /// To itself: to its elements, or to its fields.
    own: Fate,
    /// To the containers in it.
    inside: Fate,
    /// Where it is asked for something.
    asked: Vec<Use>,
    /// All containers in it were made for it, so what others of its kind share is nothing to it.
    whole: bool,
    /// The changes of what is in it.
    through: Vec<(ExprId, Way<'a>)>,
}

#[derive(Default)]
struct Fate {
    changes: Vec<Use>,
    changed: Vec<ExprId>,
    given: Vec<Use>,
}

impl Life<'_> {
    /// Whether no change can come after one of those was given to something else.
    fn settles(&self, of: &Fate, given: &[&Fate]) -> bool {
        let given = given.iter().flat_map(|g| &g.given);
        of.changes.iter().all(|c| !c.around.late && !given.clone().any(|g| self.follows(c, g)))
    }

    /// Whether `c` can happen after `g`.
    fn follows(&self, c: &Use, g: &Use) -> bool {
        if g.around.leaves {
            return c.around.leaves && c.at > g.at;
        }
        let round = |u: &Use| u.loops.get(self.loops).copied();
        c.at > g.at || round(c).is_some() && round(c) == round(g)
    }

    /// Whether it went to no more than one place, once, and was not looked at under its own name
    /// after that.
    fn moves(&self) -> bool {
        let given = &self.own.given;
        given.len() < 2
            && given
                .iter()
                .all(|g| g.loops.len() == self.loops && !self.asked.iter().any(|a| self.follows(a, g)))
    }
}

/// What is done with something.
#[derive(Clone, Copy)]
enum Done {
    Given,
    Changed(ExprId),
}

struct Walk<'a, 'b> {
    known: &'a Known<'a>,
    /// What methods do with their parameters; nothing while that is still looked for.
    lent: &'b Lent<'a>,
    /// The methods that give something new.
    gives: &'b HashSet<&'a MethodKey>,
    at: usize,
    loops: Vec<usize>,
    next: usize,
    lives: HashMap<&'a str, Life<'a>>,
    /// Those whose names went to other locals.
    before: Vec<Life<'a>>,
    /// The parameters of the method that are looked at: the place of each, what happens to it, and
    /// whether the method keeps it.
    params: HashMap<&'a str, (usize, Loan<'a>, bool)>,
    /// The parameters that the method only has as a loan: what happens to them is their owner's.
    own: HashSet<&'a str>,
    /// The changes that methods make to what is not only a local's.
    bad: Vec<ExprId>,
    through: Vec<(ExprId, Way<'a>)>,
    /// The containers that are put into a place while another can have them.
    twice: HashSet<u32>,
    /// Whether it is a constructor.
    makes: bool,
    /// Whether all that the method returns so far is new.
    returned: Option<bool>,
}

impl<'a, 'b> Walk<'a, 'b> {
    fn new(known: &'a Known<'a>, lent: &'b Lent<'a>, gives: &'b HashSet<&'a MethodKey>) -> Walk<'a, 'b> {
        Walk {
            known,
            lent,
            gives,
            at: 0,
            loops: Vec::new(),
            next: 0,
            lives: HashMap::new(),
            before: Vec::new(),
            params: HashMap::new(),
            own: HashSet::new(),
            bad: Vec::new(),
            through: Vec::new(),
            twice: HashSet::new(),
            makes: false,
            returned: None,
        }
    }

    fn ty(&self, e: &Expr) -> Option<Ty> {
        self.known.f.exprs.get(e.id as usize).copied().flatten()
    }

    fn matters(&self, e: &Expr) -> bool {
        self.ty(e).is_none_or(|t| matters(self.known.p, self.known.f, t, 0))
    }

    fn holds(&self, e: &Expr) -> bool {
        self.ty(e).is_some_and(|t| is_container(self.known.f.shape(t)))
    }

    /// The way to a container, or to what has a name. None if there are other objects on it.
    fn way(&self, e: &'a Expr) -> Option<Way<'a>> {
        let (of, class) = match &e.kind {
            ExprKind::Local(_) | ExprKind::This => {
                let name = named(e)?;
                let made = self.makes && name == "this";
                return Some(Way { name, nodes: Vec::new(), class: None, made });
            }
            ExprKind::Field { obj, class, .. } if named(obj).is_some() => (&**obj, Some(class.as_str())),
            ExprKind::Index { array, .. } => (&**array, None),
            ExprKind::Op(op, args) if gets(op) => (&args[0], None),
            _ => return None,
        };
        let mut way = self.way(of).filter(|_| self.holds(e))?;
        way.nodes.push(self.known.f.root(self.ty(e)?.node));
        way.class = way.class.or(class);
        Some(way)
    }

    /// What the way to a part of something starts with, whatever comes on the way.
    fn start(e: &'a Expr) -> Option<&'a str> {
        match &e.kind {
            ExprKind::Local(n) => Some(n),
            ExprKind::This => Some("this"),
            ExprKind::Field { obj: of, .. } | ExprKind::Index { array: of, .. } => Self::start(of),
            ExprKind::Op(op, args) if gets(op) => Self::start(&args[0]),
            _ => None,
        }
    }

    /// The methods that the call or the constructor can run, and whether those are all.
    fn runs(&self, e: &Expr) -> (Vec<&'a MethodKey>, bool) {
        let p = self.known.p;
        let keys: Vec<MethodKey> = match (&e.kind, &e.ty) {
            (ExprKind::New { ctor, .. }, Type::Class(c, _)) => vec![(c.clone(), ctor.clone())],
            (ExprKind::Call { class, method, recv: None, .. }, _) => vec![(class.clone(), method.clone())],
            (ExprKind::Call { class, method, direct: true, .. }, _) => {
                p.implementation(class, method).map(|c| (c, method.clone())).into_iter().collect()
            }
            (ExprKind::Call { class, method, .. }, _) => {
                p.targets(class, method).into_iter().map(|(_, c)| (c, method.clone())).collect()
            }
            _ => Vec::new(),
        };
        let known: Vec<_> = keys.iter().filter_map(|k| Some(p.methods.get_key_value(k)?.0)).collect();
        let function = matches!(&e.kind, ExprKind::Call { method, recv: Some(_), .. }
            if self.known.functions.contains(method.as_str()));
        let all = !known.is_empty() && known.len() == keys.len() && !function;
        (known, all)
    }

    /// Whether the value is something that nobody else has.
    fn is_new(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::NewArray(_) | ExprKind::Items(_) => true,
            ExprKind::Op(name, _) => {
                matches!(
                    name.as_str(),
                    "array.clone" | "str.chars" | "str.split" | "str.split_limit" | crate::spent::MOVED
                ) || name.split('.').nth(1).is_some_and(|n| {
                    n.starts_with("new") || n.contains("copy") || matches!(n, "sized" | "empty")
                })
            }
            ExprKind::New { .. } => {
                let (to, all) = self.runs(e);
                all && to.iter().all(|k| self.lent.contains_key(&(*k, THIS)))
            }
            ExprKind::Call { .. } if !self.gives.is_empty() => {
                let (to, all) = self.runs(e);
                all && to.iter().all(|k| self.gives.contains(k))
            }
            _ => false,
        }
    }

    /// Whether nobody else has a container that the value leads to.
    fn is_apart(&self, e: &Expr) -> bool {
        let deep = |t: &[Ty]| {
            let mut all = HashSet::new();
            t.iter().for_each(|t| hold(self.known.f, *t, &mut all));
            !all.is_empty()
        };
        let Some(t) = self.ty(e) else { return false };
        match &e.kind {
            ExprKind::Lambda { .. } => false,
            _ if !deep(&[t]) => true,
            ExprKind::NewArray(_) => true,
            ExprKind::Items(all) => all.iter().all(|a| self.is_apart(a)),
            _ if !self.is_new(e) => false,
            ExprKind::Op(name, args) if !name.contains("copy") && !name.contains("clone") => {
                args.iter().all(|a| self.is_apart(a) && !self.ty(a).is_some_and(|t| deep(&[t])))
            }
            _ => !deep(&self.known.f.node(t).args),
        }
    }

    /// The value goes into what is reached through `of`, `once` or into many places.
    fn fill(&mut self, of: &'a Expr, value: &'a Expr, once: bool) {
        let mut all = HashSet::new();
        self.ty(value).into_iter().for_each(|t| hold(self.known.f, t, &mut all));
        if !(self.is_apart(value) && (once || all.is_empty()))
            && let Some(life) = Self::start(of).and_then(|n| self.lives.get_mut(n))
        {
            life.whole = false;
        }
    }

    /// The change goes through to something in what has a name.
    fn goes_through(&mut self, e: ExprId, way: Way<'a>) {
        match self.lives.get_mut(way.name) {
            Some(life) if way.class.is_none() => life.through.push((e, way)),
            _ => self.through.push((e, way)),
        }
    }

    /// The value goes into a place: a field, an element.
    fn store(&mut self, e: &'a Expr) {
        let Some(t) = self.ty(e) else { return };
        match &e.kind {
            ExprKind::Cond { t, e, .. } => {
                self.store(t);
                self.store(e);
            }
            ExprKind::Cast(e) => self.store(e),
            // Where else it goes is known in the end.
            ExprKind::Local(n) if self.lives.contains_key(n.as_str()) => {}
            _ if self.is_new(e) => {}
            _ => hold(self.known.f, t, &mut self.twice),
        }
    }

    /// Hands the argument, or the object that a method runs on, to the methods' parameter `i`; `false`
    /// if one of them can keep it.
    fn lend(&mut self, a: &'a Expr, to: &[&'a MethodKey], i: usize, around: Around) -> bool {
        let Some(way) = self.way(a) else { return false };
        let name = way.name;
        let deep = named(a).is_none();
        if around.late || deep && !self.holds(a) {
            return false;
        }
        if let Some((_, loan, _)) = self.params.get_mut(name) {
            loan.onto.extend(to.iter().map(|k| (*k, i, deep.then(|| way.clone()))));
            self.asked(a, around);
            return true;
        }
        if self.own.contains(name) && !self.lives.contains_key(name) {
            self.asked(a, around);
            return true;
        }
        let lent: Vec<&Loan> = to.iter().filter_map(|k| self.lent.get(&(*k, i))).collect();
        if lent.len() < to.len() || !self.lives.contains_key(name) {
            return false;
        }
        let changed: Vec<ExprId> = lent.iter().flat_map(|l| &l.changed).copied().collect();
        let inside: Vec<ExprId> = lent.iter().flat_map(|l| &l.inside).copied().collect();
        let shows = lent.iter().any(|l| l.shows);
        // What the methods put there can be somebody else's.
        let filled = |t: Ty, ids: &[ExprId]| {
            let mut all = HashSet::new();
            hold(self.known.f, t, &mut all);
            !ids.is_empty() && !all.is_empty()
        };
        let args = |t: Ty| self.known.f.node(t).args.clone();
        let whole = self.ty(a).is_some_and(|t| {
            !args(t).iter().any(|t| filled(*t, &changed) || args(*t).iter().any(|t| filled(*t, &inside)))
        });
        self.asked(a, around);
        self.at += 1;
        let (at, loops) = (self.at, self.loops.clone());
        let now = || Use { at, loops: loops.clone(), around };
        self.lives.get_mut(name).expect("a local").whole &= whole;
        for (ids, deep) in [(changed, deep), (inside, true)] {
            if ids.is_empty() {
                continue;
            }
            if deep {
                ids.iter().for_each(|e| self.goes_through(*e, way.clone()));
            }
            let life = self.lives.get_mut(name).expect("a local");
            let fate = if deep { &mut life.inside } else { &mut life.own };
            fate.changes.push(now());
            fate.changed.extend(ids);
        }
        if shows {
            self.lives.get_mut(name).expect("a local").inside.given.push(now());
        }
        true
    }

    fn stmts(&mut self, body: &'a [Stmt], around: Around) {
        body.iter().for_each(|s| self.stmt(s, around));
    }

    fn stmt(&mut self, s: &'a Stmt, around: Around) {
        match &s.kind {
            StmtKind::Let { name, init, .. } => {
                if let Some(e) = init {
                    self.expr(e, around);
                    if self.is_new(e) {
                        let whole = self.is_apart(e);
                        let life = Life { loops: self.loops.len(), ty: self.ty(e), whole, ..Life::default() };
                        self.before.extend(self.lives.insert(name, life));
                    } else {
                        self.before.extend(self.lives.remove(name.as_str()));
                    }
                }
            }
            StmtKind::Return(Some(e)) => {
                self.expr(e, Around { leaves: !around.stays, ..around });
                if around.late {
                    // It can be what a container is filled with.
                    self.store(e);
                } else {
                    let new = self.is_new(e)
                        || matches!(&e.kind, ExprKind::Local(n) if self.lives.contains_key(n.as_str()));
                    self.returned = self.returned.map(|all| all && new);
                }
            }
            StmtKind::Construct { on: Type::Class(c, _), ctor, args, .. } => {
                let known = self.known.p.methods.get_key_value(&(c.clone(), ctor.clone()));
                let to: Vec<_> = known.map(|(k, _)| k).into_iter().collect();
                self.on_this(&to, around);
                self.to(&to, known.is_some(), args, around);
            }
            StmtKind::Loop { .. } => {
                self.next += 1;
                self.loops.push(self.next);
                self.parts(s, around);
                self.loops.pop();
            }
            StmtKind::Each { over, body, .. } => {
                self.on(over, around);
                self.elements(over, around);
                self.next += 1;
                self.loops.push(self.next);
                self.stmts(body, around);
                self.loops.pop();
            }
            StmtKind::Try { last, .. } if !last.is_empty() => {
                self.parts(s, Around { stays: true, ..around });
            }
            _ => self.parts(s, around),
        }
    }

    /// The constructor of the class above runs on the same object.
    fn on_this(&mut self, to: &[&'a MethodKey], around: Around) {
        if let Some((_, loan, _)) = self.params.get_mut("this") {
            loan.onto.extend(to.iter().map(|k| (*k, THIS, None)));
        } else if !self.own.contains("this") {
            self.note("this", around, Done::Given, false);
            let lent: Vec<ExprId> = to
                .iter()
                .filter_map(|k| self.lent.get(&(*k, THIS)))
                .flat_map(|l| l.changed.iter().chain(&l.inside).copied())
                .collect();
            self.bad.extend(lent);
        }
    }

    fn parts(&mut self, s: &'a Stmt, around: Around) {
        let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
        stmt_children(s, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
        exprs.into_iter().for_each(|e| self.expr(e, around));
        stmts.into_iter().for_each(|s| self.stmt(s, around));
    }

    fn expr(&mut self, e: &'a Expr, around: Around) {
        if let Some(name) = named(e) {
            return self.note(name, around, Done::Given, false);
        }
        let mut change = None;
        match &e.kind {
            ExprKind::Lambda { body, .. } => {
                return self.stmts(body, Around { leaves: false, stays: true, late: true });
            }
            ExprKind::Field { .. } | ExprKind::Index { .. } => self.part(e, around),
            ExprKind::Op(op, _) if gets(op) => self.part(e, around),
            // Whether it is there.
            ExprKind::Binary { op: BinOp::Eq | BinOp::Ne, l, r } if matches!(r.kind, ExprKind::Null) => {
                self.on(l, around);
            }
            ExprKind::Assign { target, value } | ExprKind::Update { target, value, .. } => {
                self.expr(value, around);
                match &target.kind {
                    ExprKind::Index { array, index } => {
                        self.store(value);
                        self.fill(array, value, true);
                        self.expr(index, around);
                        self.on(array, around);
                        change = Some(&**array);
                    }
                    ExprKind::Field { obj, class, .. } => {
                        self.store(value);
                        match named(obj) {
                            Some(name) => {
                                let made = self.makes && name == "this";
                                let way = Way { name, nodes: Vec::new(), class: Some(class), made };
                                self.through.push((target.id, way));
                                self.note(name, around, Done::Changed(target.id), false);
                            }
                            None => self.on(obj, around),
                        }
                    }
                    // Another one from here on.
                    ExprKind::Local(n) => {
                        if let Some(life) = self.lives.remove(n.as_str()) {
                            self.bad.extend(life.own.changed.iter().chain(&life.inside.changed));
                            self.before.push(life);
                        }
                        if let Some((_, _, kept)) = self.params.get_mut(n.as_str()) {
                            *kept = true;
                        }
                    }
                    _ => {
                        self.store(value);
                        self.expr(target, around);
                    }
                }
            }
            ExprKind::Op(name, args) => {
                let changed = usize::from(name == "array.copy") * 2;
                if let Some(of) = args.first()
                    && (self.matters(e) || args.iter().any(|a| matches!(a.kind, ExprKind::Lambda { .. })))
                {
                    self.elements(of, around);
                }
                for (i, a) in args.iter().enumerate() {
                    let asks = i == 0 && self.only_asks(e, a);
                    if asks || self.known.written.contains(&a.id) && i == changed {
                        self.on(a, around);
                    } else {
                        self.expr(a, around);
                    }
                    if i > 0 && !asks {
                        self.store(a);
                        // One value in many places.
                        if (name.contains("fill") || name == "list.copies")
                            && let Some(t) = self.ty(a)
                        {
                            hold(self.known.f, t, &mut self.twice);
                        }
                    }
                }
                // What one container has goes into another.
                if self.is_new(e) || name == "array.copy" {
                    let f = self.known.f;
                    let of: Vec<Ty> = args.iter().filter_map(|a| self.ty(a)).collect();
                    of.iter().flat_map(|t| &f.node(*t).args).for_each(|t| hold(f, *t, &mut self.twice));
                }
                change = args.get(changed);
                if let Some(of) = change.filter(|of| self.known.written.contains(&of.id)) {
                    let once = !name.contains("fill");
                    args.iter().filter(|a| a.id != of.id).for_each(|a| self.fill(of, a, once));
                }
            }
            ExprKind::Items(all) => {
                for a in all {
                    self.expr(a, around);
                    self.store(a);
                }
            }
            ExprKind::Call { args, recv, .. } => {
                if let Some(recv) = recv {
                    let (to, all) = self.runs(e);
                    self.to_one(&to, all, recv, THIS, around);
                }
                self.hand(e, args, around);
            }
            ExprKind::New { args, .. } => self.hand(e, args, around),
            _ => {
                let (mut exprs, mut stmts) = (Vec::new(), Vec::new());
                children(e, &mut |e| exprs.push(e), &mut |s| stmts.push(s));
                exprs.into_iter().for_each(|e| self.expr(e, around));
                stmts.into_iter().for_each(|s| self.stmt(s, around));
            }
        }
        if let Some(changed) = change
            && self.known.written.contains(&changed.id)
            && let Some(way) = self.way(changed)
        {
            let deep = named(changed).is_none();
            let name = way.name;
            if deep {
                self.goes_through(changed.id, way);
            }
            self.note(name, around, Done::Changed(changed.id), deep);
        }
    }

    /// A part of something, for its value.
    fn part(&mut self, e: &'a Expr, around: Around) {
        self.asked(e, around);
        if let Some(name) = Self::start(e)
            && self.matters(e)
        {
            self.note(name, around, Done::Given, true);
        }
    }

    /// Something gets at the elements of a container.
    fn elements(&mut self, of: &'a Expr, around: Around) {
        let (Some(name), Some(t)) = (Self::start(of), self.ty(of)) else { return };
        let (p, f) = (self.known.p, self.known.f);
        if f.node(t).args.iter().any(|t| matters(p, f, *t, 0)) {
            self.note(name, around, Done::Given, true);
        }
    }

    /// The way to a part of something: only what is reckoned out on it counts.
    fn asked(&mut self, e: &'a Expr, around: Around) {
        if let Some(name) = named(e) {
            self.at += 1;
            let at = Use { at: self.at, loops: self.loops.clone(), around };
            if let Some(life) = self.lives.get_mut(name) {
                life.asked.push(at);
            }
            return;
        }
        let (of, at) = match &e.kind {
            ExprKind::Field { obj, .. } => (&**obj, None),
            ExprKind::Index { array, index } => (&**array, Some(&**index)),
            ExprKind::Op(op, args) if gets(op) => (&args[0], args.get(1)),
            _ => return,
        };
        self.on(of, around);
        at.into_iter().for_each(|at| self.expr(at, around));
    }

    /// Hands the arguments to what the call runs.
    fn hand(&mut self, call: &'a Expr, args: &'a [Expr], around: Around) {
        let (to, all) = self.runs(call);
        self.to(&to, all, args, around);
    }

    fn to(&mut self, to: &[&'a MethodKey], all: bool, args: &'a [Expr], around: Around) {
        for (i, a) in args.iter().enumerate() {
            self.to_one(to, all, a, i, around);
        }
    }

    fn to_one(&mut self, to: &[&'a MethodKey], all: bool, a: &'a Expr, i: usize, around: Around) {
        if all && self.lend(a, to, i, around) {
            return;
        }
        self.expr(a, around);
        // A new one that only the method sees can change.
        if !self.is_new(a) {
            let lent = to.iter().filter_map(|k| self.lent.get(&(*k, i)));
            self.bad.extend(lent.flat_map(|l| l.changed.iter().chain(&l.inside)));
        }
    }

    /// What something is asked of: a local is not given away by that, but for a function that asks
    /// later.
    fn on(&mut self, e: &'a Expr, around: Around) {
        if !around.late && named(e).is_some() {
            return self.asked(e, around);
        }
        match &e.kind {
            ExprKind::Field { .. } | ExprKind::Index { .. } if !around.late => self.asked(e, around),
            ExprKind::Op(op, _) if gets(op) && !around.late => self.asked(e, around),
            _ => self.expr(e, around),
        }
    }

    /// Whether the operation on `on` gives something of its own, such as a copy, or an element: no other
    /// way to the container.
    fn only_asks(&self, e: &Expr, on: &Expr) -> bool {
        if self.is_new(e) {
            return true;
        }
        let (Some(from), Some(to)) = (self.ty(on), self.ty(e)) else { return false };
        let f = self.known.f;
        let from = f.node(from);
        let element = from.args.iter().any(|a| f.root(a.node) == f.root(to.node));
        let shape = f.shape(to);
        element || !is_container(shape) && *shape != Shape::Entry
    }

    /// Something is done with what has the name, or with something in it.
    fn note(&mut self, name: &str, around: Around, done: Done, inside: bool) {
        self.at += 1;
        if let Some((_, loan, kept)) = self.params.get_mut(name) {
            match done {
                _ if around.late => *kept = true,
                Done::Changed(id) if inside => _ = loan.inside.insert(id),
                Done::Changed(id) => _ = loan.changed.insert(id),
                Done::Given if inside => loan.shows = true,
                Done::Given => *kept = true,
            }
            return;
        }
        let Some(life) = self.lives.get_mut(name) else { return };
        let at = Use { at: self.at, loops: self.loops.clone(), around };
        let fate = if inside { &mut life.inside } else { &mut life.own };
        match done {
            Done::Changed(id) => {
                fate.changes.push(at);
                fate.changed.push(id);
            }
            Done::Given => fate.given.push(at),
        }
    }
}

/// Whether who has a value of the type can see that something changes it.
fn matters(p: &Closed, f: &Facts, t: Ty, depth: u32) -> bool {
    match f.shape(t) {
        Shape::Prim(_) | Shape::Str | Shape::Void | Shape::Unknown => false,
        Shape::Class(c) => p.classes.get(c).is_none_or(|c| c.kind != ClassKind::Enum),
        Shape::Opt | Shape::Entry => depth > 4 || f.node(t).args.iter().any(|a| matters(p, f, *a, depth + 1)),
        _ => true,
    }
}

/// The name that something has.
fn named(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Local(n) => Some(n),
        ExprKind::This => Some("this"),
        _ => None,
    }
}

/// Whether the operation gives what is in a place of a container.
fn gets(op: &str) -> bool {
    matches!(op, "list.get" | "map.get")
}
