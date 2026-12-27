//! Makes the program concrete and closed: starting at its entry, it keeps the classes and methods
//! that can run, a copy of each generic one for each set of types it is used with, and turns the
//! functions that stand for the program's own interfaces into classes. After this there is no type
//! variable, and every call of a method knows the implementations it can reach.

use crate::ir::*;
use crate::left::{pass, step};
use hashbrown::{HashMap, HashSet};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{PoisonError, RwLock};

/// The program, closed: classes and methods under names of their own, `Box<I32>` and `max/2<I32>`.
#[derive(Clone, Debug, Default)]
pub struct Closed {
    pub entry: MethodKey,
    pub classes: BTreeMap<String, Class>,
    /// The methods that can run, by class and name. A constructor's is whole: its superclass's and
    /// its fields' first values are part of it.
    pub methods: BTreeMap<MethodKey, Method>,
    /// Classes that some `new` makes.
    pub created: BTreeSet<String>,
    pub failures: BTreeMap<String, String>,
    pub messages: BTreeMap<String, String>,
    pub manner: Manner,
    pub command: Option<Command>,
    /// Whether arithmetic past the end of its type's range stops the program.
    pub traps: bool,
    pub names: BTreeMap<String, String>,
    /// The texts of the files that the program finds by name.
    pub resources: BTreeMap<String, String>,
    /// The whole numbers that the source writes in base 16.
    pub hex: HashSet<i64>,
    /// The statics, by class and name, with their first values, in the order they get them.
    pub statics: Vec<Static>,
    pub exprs: u32,
    /// The class in the source that each class comes from, and what it holds.
    pub kinds: BTreeMap<String, (String, Vec<Type>)>,
    /// The values that the program needs where they are: it fails if one is missing.
    pub needed: HashSet<ExprId>,
    /// The casts to a type variable, which test nothing of what the variable stands for.
    pub untested: HashSet<ExprId>,
    /// The methods that each class says it has, with code or without, by class and name.
    pub declared: BTreeSet<(String, String)>,
    /// The enums with a constant whose making fails, where something sees that.
    pub failing: BTreeSet<String>,
    /// The statics that get a value before anything reads them.
    pub given: HashSet<(String, String)>,
    /// The classes whose only object is gone: what it had are statics.
    pub lone: BTreeSet<String>,
    /// The fields that a class has from an object that was a part of its own: where that had them.
    pub joined: BTreeMap<(String, String), (String, String)>,
    /// The fields with what threads wait for: each has a lock of its own.
    pub waits: BTreeSet<(String, String)>,
    /// Whether some arrays are lists as well.
    pub listed: bool,
    /// The class of the source that a method comes from which a class has from one above it.
    pub moved: BTreeMap<MethodKey, Class>,
    /// The parameters whose arrays have to be kept in the same way as those that they are given,
    /// though the methods only look at them.
    pub tied: BTreeSet<(MethodKey, usize)>,
    /// The methods after which nobody uses their object any more, and that hand on a part of it.
    pub takes: BTreeSet<MethodKey>,
    /// Whether the two questions that iterators are asked have been made one.
    pub asked: bool,
    /// The constants whose names are what a `match` compares with: `case OPERATOR:`.
    pub labels: HashMap<ExprId, (String, String)>,
    /// What a method calls a value of a kind that it tests for: `instanceof Integer count`.
    pub called: HashMap<(MethodKey, String), String>,
    /// How many places held each such object.
    pub held: BTreeMap<String, usize>,
    /// That of them which what is shared is called after.
    pub whole: Option<String>,
    kin: Option<Kin>,
    ran: Ran,
    /// The failures of the machine that something catches. In a large program they are looked for
    /// once: there can only be fewer later.
    pub(crate) machine: std::sync::OnceLock<BTreeSet<&'static str>>,
}

/// What the calls of a program can run, by class and method, once it does not change any more. A copy
/// of the program is there to be changed, and begins without.
#[derive(Debug, Default)]
struct Ran(RwLock<Option<Implementations>>);

/// Those of each class's methods.
type Implementations = HashMap<String, HashMap<String, Vec<MethodKey>>>;

impl Clone for Ran {
    fn clone(&self) -> Ran {
        Ran::default()
    }
}

/// As long as this is there, nobody changes the program. It has the program if it is the first one.
pub struct Unchanged<'a>(Option<&'a Closed>);

impl Drop for Unchanged<'_> {
    fn drop(&mut self) {
        if let Some(p) = self.0 {
            *p.ran.0.write().unwrap_or_else(PoisonError::into_inner) = None;
        }
    }
}

/// Which classes extend which: a large program asks it very often.
#[derive(Clone, Debug, Default)]
struct Kin {
    /// Each class, and all that it extends.
    above: HashMap<String, HashSet<String>>,
    /// The classes that objects are made of, by each class that they extend, in their order.
    made: HashMap<String, Vec<String>>,
    /// The methods that the library calls without the program saying so.
    unsaid: Vec<MethodKey>,
}

/// How a method ends that gives the field which its name begins with.
const READS: &str = "~/0";

pub type MethodKey = (String, String);

#[derive(Debug, Clone)]
pub struct Static {
    pub class: String,
    pub name: String,
    pub ty: Type,
    pub init: Option<Expr>,
    pub is_final: bool,
}

type Subst = HashMap<String, Type>;

struct Specializer<'a> {
    source: HashMap<&'a str, &'a Class>,
    out: Closed,
    /// Each closed class's class in the source and what its type variables are.
    origin: HashMap<String, (&'a str, Subst)>,
    virtual_calls: BTreeSet<(String, String, Vec<Type>)>,
    work: Vec<(String, String, Vec<Type>)>,
    /// The constants of enums whose bodies have fields: the enum, the body, the constructor that it
    /// calls, and the name of the one that does both.
    bodies: Vec<(String, String, String, String)>,
    reached: HashSet<(String, String, Vec<Type>)>,
    statics: HashSet<(String, String)>,
    statics_of: HashSet<String>,
    lambdas: u32,
    next: u32,
    /// What the locals of the method at hand hold, where the source says less than is known.
    locals: HashMap<String, Type>,
    /// What the types that leave something out stand for.
    same: HashMap<String, Vec<Type>>,
    /// Those that stand for several kinds of a class, by it: these are of theirs then.
    wide: HashMap<String, Vec<(String, Vec<Type>)>>,
    /// Those of them that are given a second value.
    changing: HashSet<String>,
    /// The operations that the interfaces' methods are for containers.
    containers: &'a BTreeMap<String, BTreeMap<String, String>>,
}

/// Gives every method that takes a value of any kind a type variable for it, so that there is a
/// version of the method for each kind it is given; and one that takes what containers can be as well
/// as objects. `equals` takes one of its own class.
pub fn open(program: &mut Program) {
    let mut declared: HashMap<&str, u32> = HashMap::new();
    for m in program.classes.iter().flat_map(|c| &c.methods) {
        *declared.entry(m.name.as_str()).or_default() += 1;
    }
    let once: HashSet<String> =
        declared.into_iter().filter(|(_, n)| *n == 1).map(|(m, _)| m.to_string()).collect();
    for c in &mut program.classes {
        let own = Type::Class(c.name.clone(), c.params.iter().cloned().map(Type::Var).collect());
        for m in &mut c.methods {
            if m.name == "equals/1" && m.params[0].ty == Type::Any {
                m.params[0].ty = own.clone();
            }
            // A method that others override stays one, and one without code is there for functions.
            let shared = !once.contains(&m.name) || m.body.is_none();
            if m.kind == MethodKind::Ctor || m.kind == MethodKind::Instance && shared {
                continue;
            }
            for p in &mut m.params {
                let (class, name, tparams) = (&c.name, &m.name, &mut m.tparams);
                if matches!(&p.ty, Type::Class(c, _) if program.containers.contains_key(c)) {
                    p.ty = Type::Any;
                }
                p.ty = p.ty.open(&mut || {
                    let v = format!("{class}.{name}.{}", tparams.len());
                    tparams.push(v.clone());
                    Type::Var(v)
                });
            }
        }
    }
}

/// How often the kinds of interfaces are looked at that stand for narrower ones.
const DEPTH: usize = 4;

pub fn close(program: &Program) -> Result<Closed, String> {
    // A type that leaves out what a class holds (`Bus<?>`) means the one kind of it that there is,
    // or that there are objects of.
    let first = close_with(program, HashMap::new(), HashMap::new())?;
    let made: HashSet<&str> = first.created.iter().flat_map(|c| first.all_supers(c)).collect();
    let mut kinds: HashMap<&str, (Vec<&String>, Vec<&String>)> = HashMap::new();
    // A class that says it is a `Visitor<Object>` leaves nothing out.
    let whole = first.classes.values().filter(|c| first.kinds.get(&c.name).is_none_or(|k| k.1.is_empty()));
    let said: HashSet<&str> = whole.flat_map(|c| first.supers(&c.name)).collect();
    for (name, (class, args)) in &first.kinds {
        if args.is_empty() || said.contains(name.as_str()) && args.iter().any(Type::vague) {
            continue;
        }
        let (vague, whole) = kinds.entry(class.as_str()).or_default();
        if args.iter().any(Type::vague) { vague.push(name) } else { whole.push(name) }
    }
    let mut same = HashMap::new();
    let mut wide: HashMap<String, Vec<(String, Vec<Type>)>> = HashMap::new();
    let mut used = None;
    for (vague, whole) in kinds.into_values() {
        let (objects, none): (Vec<_>, Vec<_>) = if whole.len() == 1 {
            (whole, Vec::new())
        } else {
            whole.into_iter().partition(|name| made.contains(name.as_str()))
        };
        let [one] = objects[..] else {
            for v in vague {
                let (class, args) = &first.kinds[v];
                let mut of = objects.iter().copied().filter(|k| covers(&first, args, &first.kinds[*k].1));
                let used = used.get_or_insert_with(|| crate::plan::held_types(&first));
                match (of.next(), of.next()) {
                    (Some(one), None) => _ = same.insert(v.clone(), first.kinds[one].1.clone()),
                    (Some(_), Some(_)) if used.contains(v) && !first.created.contains(v) => {
                        wide.entry(class.clone()).or_default().push((v.clone(), args.clone()));
                    }
                    _ => {}
                }
            }
            continue;
        };
        let one = &first.kinds[one].1;
        // Nor does one say more that has what the kind has as something wider.
        let wider = |name: &&String| {
            first.kinds[*name].1.iter().zip(one).all(|(a, own)| match (a, own) {
                (Type::Class(a, _), Type::Class(own, _)) => first.extends(own, a),
                _ => a == own,
            })
        };
        // A `Gatherer<?, Text>` is no `Gatherer<Integer, Numbers>`, though there is no other.
        let fits = |name: &&String| covers(&first, &first.kinds[*name].1, one);
        let meant = vague.into_iter().filter(fits).chain(none.into_iter().filter(wider));
        same.extend(meant.map(|v| (v.clone(), one.clone())));
    }
    drop((said, made));
    // One that holds others of them holds those that they are then.
    let known: Vec<(String, Vec<Type>)> = same.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    for (name, one) in known {
        let (class, args) = &first.kinds[&name];
        let args: Vec<Type> = args.iter().map(|a| meant(a, &first, &same)).collect();
        same.insert(key(class, &args), one);
    }
    let mut out = if same.is_empty() && wide.is_empty() {
        first
    } else {
        close_with(program, same.clone(), wide.clone())?
    };
    for _ in 0..DEPTH {
        if !crate::narrower::widen(program, &out, &mut wide) {
            break;
        }
        out = close_with(program, same.clone(), wide.clone())?;
    }
    crate::left::passes(&mut out, made_simple);
    Ok(out)
}

/// Whether a kind of a class that leaves something out can be the other one.
fn covers(p: &Closed, vague: &[Type], whole: &[Type]) -> bool {
    fn one(p: &Closed, vague: &Type, whole: &Type) -> bool {
        match (vague, whole) {
            (Type::Any, _) => true,
            (Type::Class(a, _), Type::Class(b, _)) => match (p.kinds.get(a), p.kinds.get(b)) {
                (Some((a, x)), Some((b, y))) if a == b => covers(p, x, y),
                _ => a == b,
            },
            _ => {
                let (a, b) = (vague.parts(), whole.parts());
                std::mem::discriminant(vague) == std::mem::discriminant(whole)
                    && a.len() == b.len()
                    && a.iter().zip(&b).all(|(a, b)| one(p, a, b))
            }
        }
    }
    vague.iter().zip(whole).all(|(a, b)| one(p, a, b))
}

/// The type with the kinds of classes that are meant by those in it.
fn meant(t: &Type, p: &Closed, same: &HashMap<String, Vec<Type>>) -> Type {
    match t {
        Type::Class(n, _) => match (same.get(n), p.kinds.get(n)) {
            (Some(args), Some((class, _))) => Type::Class(key(class, args), Vec::new()),
            _ => t.clone(),
        },
        other => other.map(&mut |t| meant(t, p, same)),
    }
}

fn close_with(
    program: &Program,
    same: HashMap<String, Vec<Type>>,
    wide: HashMap<String, Vec<(String, Vec<Type>)>>,
) -> Result<Closed, String> {
    let source = program.classes.iter().map(|c| (c.name.as_str(), c)).collect();
    let mut s = Specializer {
        source,
        out: Closed {
            failures: program.failures.clone(),
            messages: program.messages.clone(),
            names: program.names.clone(),
            resources: program.resources.clone(),
            hex: program.hex.iter().copied().collect(),
            manner: program.manner,
            command: program.command.clone(),
            traps: program.overflow == Overflow::Trap,
            ..Closed::default()
        },
        origin: HashMap::new(),
        virtual_calls: BTreeSet::new(),
        work: Vec::new(),
        bodies: Vec::new(),
        reached: HashSet::new(),
        statics: HashSet::new(),
        statics_of: HashSet::new(),
        lambdas: 0,
        next: 1,
        locals: HashMap::new(),
        same,
        wide,
        changing: HashSet::new(),
        containers: &program.containers,
    };
    let entry = s.class(&program.entry.0, &[]);
    s.reach(&entry, &program.entry.1, &[]);
    s.out.entry = (entry, program.entry.1.clone());
    for f in program.failures.values() {
        s.class(f, &[]);
    }
    loop {
        while let Some((class, method, targs)) = s.work.pop() {
            s.method(&class, &method, &targs)?;
        }
        while let Some((class, body, ctor, name)) = s.bodies.pop() {
            s.body_constructor(&class, &body, &ctor, name)?;
        }
        let calls: Vec<_> = s.virtual_calls.iter().cloned().collect();
        s.out.settle();
        let kin = s.out.kin.take().unwrap_or_default();
        for (class, method, targs) in &calls {
            for c in kin.made.get(class).into_iter().flatten() {
                if let Some(owner) = s.implementation(c, method) {
                    s.reach(&owner, method, targs);
                } else if let Some(name) = method.strip_suffix(READS) {
                    s.reads(c, name);
                }
            }
        }
        if s.work.is_empty() && s.bodies.is_empty() {
            break;
        }
    }
    s.name_objects();
    s.say_widely();
    s.out.settle();
    s.complete()?;
    crate::any_kind::refuse(&mut s.out);
    crate::titles::title(&mut s.out);
    s.inline_accessors();
    s.order_statics();
    s.out.exprs = s.next;
    Ok(s.out)
}

/// What can be said of the program as a whole once it is closed.
fn made_simple(p: &mut Closed) {
    pass("found", p, crate::found::improve);
    pass("listed", p, crate::listed::listed);
    pass("threads", p, crate::threads::improve);
    pass("idle handlers", p, crate::failures::without_idle);
    pass("bridges", p, crate::bridges::improve);
    pass("one kind", p, crate::one_kind::named);
    pass("merged", p, crate::merged::merge);
    pass("locks", p, crate::locks::without);
    pass("markers", p, crate::markers::named);
    pass("constants", p, crate::markers::enums);
    pass("sorters", p, crate::sorters::sorters);
    if pass("stand-ins", p, crate::stand_ins::without) {
        pass("dissolved", p, dissolved);
    }
    pass("lent texts", p, crate::lent_texts::improve);
    pass("built", p, crate::built::build);
    pass("causes", p, crate::causes::given);
    pass("matchers", p, crate::matchers::matchers);
    pass("simplify", p, crate::simplify::simplify);
    pass("begun", p, crate::begun::begin);
    pass("chosen", p, crate::chosen::choose);
    pass("formats", p, crate::formats::formats);
    pass("views", p, crate::views::views);
    pass("texts", p, crate::texts::texts);
    pass("widened", p, crate::widened::widened);
    pass("remembered", p, crate::remembered::forget);
    pass("worded", p, crate::worded::word);
    pass("always", p, crate::always::always);
    pass("dissolved", p, dissolved);
    if crate::matchers::any(p) {
        // What small methods hand on is where it is used now.
        pass("matchers", p, crate::matchers::matchers);
    }
    if pass("builders", p, crate::builders::merge) {
        pass("dissolved", p, dissolved);
    }
    pass("opened", p, crate::opened::open);
    pass("unrelated", p, crate::unrelated::apart);
    pass("joined", p, crate::joined::join);
    pass("gathered", p, crate::gathered::gather);
    if pass("nexts", p, crate::nexts::improve)
        | pass("iterators", p, |p| std::mem::replace(&mut p.asked, true))
    {
        dissolved(p);
    }
    if pass("common", p, crate::common::common) {
        pass("dissolved", p, dissolved);
    }
    pass("later", p, crate::later::begin_empty);
    // What went by now may have left something without what it needs.
    if pass("stops", p, crate::always::stop_at_nothing) {
        pass("dissolved", p, dissolved);
    }
}

/// Takes away what the program can do without: one thing that goes can leave another without a use.
pub fn dissolved(p: &mut Closed) {
    // What fails does not run again: the others start again from what is known to be whole.
    let before = (!crate::left::starts_again()).then(|| p.clone());
    while dissolved_once(p).is_none() {
        match &before {
            Some(before) => p.clone_from(before),
            None => crate::left::again(),
        }
    }
}

fn dissolved_once(p: &mut Closed) -> Option<()> {
    let simplify = |p: &mut Closed| step("simplify", p, crate::simplify::simplify);
    let settings = |p: &mut Closed| step("settings", p, crate::settings::improve);
    if settings(p)? {
        simplify(p)?;
    }
    let mut idle = HashSet::new();
    for round in 1..=30 {
        if !crate::dissolve::dissolve(p, &mut idle)? && !settings(p)? {
            break;
        }
        crate::passed_step(&format!("    dissolved, round {round}"));
        simplify(p)?;
        crate::passed_step("    simplified");
        if round <= 3 {
            step("outset", p, crate::outset::give)?;
        }
    }
    Some(())
}

pub fn key(name: &str, args: &[Type]) -> String {
    if args.is_empty() {
        return name.to_string();
    }
    let args: Vec<String> = args.iter().map(type_key).collect();
    format!("{name}<{}>", args.join(","))
}

pub fn type_key(t: &Type) -> String {
    match t {
        Type::Class(n, args) => key(n, args),
        other => format!("{other:?}"),
    }
}

fn is_unsaid(k: &MethodKey) -> bool {
    crate::touches::UNSAID.contains(&k.1.as_str())
}

impl Closed {
    pub fn extends(&self, class: &str, of: &str) -> bool {
        if let Some(above) = self.kin.as_ref().and_then(|k| k.above.get(class)) {
            return above.contains(of);
        }
        class == of
            || self.classes.get(class).is_some_and(|c| {
                c.supers.iter().any(|s| matches!(s, Type::Class(n, _) if self.extends(n, of)))
            })
    }

    /// Whether something in the program is of the class, for all that is known: an `Origin<?>` can be
    /// an `Origin<Reader>`.
    pub fn has_objects(&self, class: &str) -> bool {
        let made = |of: &str| self.made(of).next().is_some();
        let Some((source, args)) = self.kinds.get(class).filter(|_| !made(class)) else { return made(class) };
        !args.is_empty() && self.kinds.iter().any(|(k, (of, _))| of == source && made(k))
    }

    /// The class and all that it extends.
    pub fn all_supers<'a>(&'a self, class: &'a str) -> Vec<&'a str> {
        let mut out = vec![class];
        let mut i = 0;
        while let Some(&c) = out.get(i) {
            for s in self.supers(c) {
                if !out.contains(&s) {
                    out.push(s);
                }
            }
            i += 1;
        }
        out
    }

    /// Notes which classes extend which. The classes, and those that are made, stay the same from
    /// here on.
    pub fn settle(&mut self) {
        let unsaid = self.methods.keys().filter(|k| is_unsaid(k)).cloned().collect();
        let mut kin = Kin { unsaid, ..Kin::default() };
        for c in self.classes.keys() {
            let mut open = vec![c.as_str()];
            let mut above = HashSet::new();
            while let Some(a) = open.pop() {
                if above.insert(a.to_string()) {
                    open.extend(self.supers(a));
                }
            }
            if self.created.contains(c) {
                for a in &above {
                    kin.made.entry(a.clone()).or_default().push(c.clone());
                }
            }
            kin.above.insert(c.clone(), above);
        }
        self.kin = Some(kin);
    }

    /// Where a line of the method is, for messages.
    pub fn place_in(&self, method: &MethodKey, line: u32) -> String {
        match self.moved.get(method) {
            Some(c) if !c.file.is_empty() => format!("{}:{line}", c.file),
            _ => self.place(&method.0, line),
        }
    }

    /// Where a line of the class's code is, for messages.
    pub fn place(&self, class: &str, line: u32) -> String {
        match self.classes.get(class) {
            Some(c) if !c.file.is_empty() => format!("{}:{line}", c.file),
            _ => format!("line {line}"),
        }
    }

    /// The class that `class` gets `method` from: itself, else its superclass, else an interface.
    pub fn implementation(&self, class: &str, method: &str) -> Option<String> {
        self.runs(class, method).map(str::to_string)
    }

    /// The class whose code runs when an object of `class` is asked for the method.
    fn runs<'a>(&'a self, class: &'a str, method: &str) -> Option<&'a str> {
        if self.methods.get(&(class, method) as &dyn Names).is_some_and(|m| m.body.is_some()) {
            return Some(class);
        }
        self.nearest(self.classes.get(class)?, &|of| self.runs(of, method))
    }

    /// What the first of the class's supertypes gives, unless it has that from one that a later supertype
    /// extends: what an interface says anew goes before what a superclass has from the interface's own.
    pub fn nearest<'a>(
        &self,
        class: &'a Class,
        given: &dyn Fn(&'a str) -> Option<&'a str>,
    ) -> Option<&'a str> {
        let supers = class.supers.iter().filter_map(|s| match s {
            Type::Class(n, _) => given(n),
            _ => None,
        });
        supers.reduce(|first, other| if other != first && self.extends(other, first) { other } else { first })
    }

    /// The methods that the library can call on the program's objects without the program saying so.
    pub fn unsaid(&self) -> impl Iterator<Item = &MethodKey> {
        let known = self.kin.as_ref().map(|k| k.unsaid.iter().filter(|k| self.methods.contains_key(*k)));
        let own = self.kin.is_none().then(|| self.methods.keys().filter(|k| is_unsaid(k)));
        known.into_iter().flatten().chain(own.into_iter().flatten())
    }

    /// Whether the class itself says that its objects have the method.
    pub fn declares(&self, class: &str, method: &str) -> bool {
        self.declares_itself(class, method)
            || self.methods.contains_key(&(class.to_string(), method.to_string()))
    }

    /// The same, but for a method that it was given by one of the passes.
    pub fn declares_itself(&self, class: &str, method: &str) -> bool {
        // A version for some types is under the method's name and theirs.
        let of = method.split_once('<').map_or(method, |(of, _)| of);
        self.declared.contains(&(class.to_string(), of.to_string()))
    }

    /// The classes of the objects that a variable of the class can hold.
    pub fn made<'a>(&'a self, class: &'a str) -> impl Iterator<Item = &'a String> {
        let known = self.kin.as_ref().and_then(|k| k.made.get(class));
        let own = self.kin.is_none().then(|| self.created.iter().filter(|c| self.extends(c, class)));
        known.into_iter().flatten().chain(own.into_iter().flatten())
    }

    /// Remembers what calls can run, as long as the program stays as it is.
    pub fn unchanged(&self) -> Unchanged<'_> {
        let mut ran = self.ran.0.write().unwrap_or_else(PoisonError::into_inner);
        let first = ran.is_none();
        ran.get_or_insert_default();
        Unchanged(first.then_some(self))
    }

    /// The implementations that a call of `method` on a `class` can run, by the object's class.
    pub fn targets(&self, class: &str, method: &str) -> Vec<(String, String)> {
        let known = self.ran.0.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(found) = known.as_ref().and_then(|k| k.get(class)?.get(method)) {
            return found.clone();
        }
        let remembers = known.is_some();
        drop(known);
        let found: Vec<MethodKey> =
            self.made(class).filter_map(|c| Some((c.clone(), self.implementation(c, method)?))).collect();
        if remembers && let Some(known) = &mut *self.ran.0.write().unwrap_or_else(PoisonError::into_inner) {
            known.entry_ref(class).or_default().insert(method.to_string(), found.clone());
        }
        found
    }

    /// The classes whose code such a call can run, each once.
    pub fn owners<'a>(&'a self, class: &'a str, method: &str) -> Vec<&'a str> {
        let mut out: Vec<&str> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for of in self.made(class) {
            out.extend(self.runs(of, method).filter(|o| seen.insert(o)));
        }
        out
    }

    pub fn supers<'a>(&'a self, class: &'a str) -> impl Iterator<Item = &'a str> {
        self.classes.get(class).into_iter().flat_map(|c| &c.supers).filter_map(|s| match s {
            Type::Class(n, _) => Some(n.as_str()),
            _ => None,
        })
    }

    /// The class that declares the instance field `name` that an object of `class` has.
    pub fn declaring(&self, class: &str, name: &str) -> Option<&str> {
        let (k, c) = self.classes.get_key_value(class)?;
        if c.fields.iter().any(|f| f.name == name && !f.is_static) {
            return Some(k);
        }
        c.supers.iter().find_map(|s| match s {
            Type::Class(n, _) => self.declaring(n, name),
            _ => None,
        })
    }
}

/// A class and a method, to look for what is known by a [`MethodKey`] without making one.
trait Names {
    fn names(&self) -> (&str, &str);
}

impl Names for MethodKey {
    fn names(&self) -> (&str, &str) {
        (&self.0, &self.1)
    }
}

impl Names for (&str, &str) {
    fn names(&self) -> (&str, &str) {
        *self
    }
}

impl<'a> std::borrow::Borrow<dyn Names + 'a> for MethodKey {
    fn borrow(&self) -> &(dyn Names + 'a) {
        self
    }
}

impl PartialEq for dyn Names + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.names() == other.names()
    }
}

impl Eq for dyn Names + '_ {}

impl PartialOrd for dyn Names + '_ {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for dyn Names + '_ {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.names().cmp(&other.names())
    }
}

/// Whether the type leaves open what a class of the program is made for: `Pair<?, ?>`.
fn hollow(ty: &Type) -> bool {
    let open = |name: &str| name.split(['<', '>', ',']).skip(1).any(|part| part == "Any");
    ty.vague() || matches!(ty, Type::Class(n, _) if open(n))
}

/// The class of an object, `x.getClass()`, that is asked for something.
fn class_of(e: &Expr) -> Option<&Expr> {
    match &e.kind {
        ExprKind::Op(op, args) if op == "needed" || op == crate::found::FIRST => class_of(&args[0]),
        ExprKind::Op(op, _) if op == "class_of" => Some(e),
        _ => None,
    }
}

/// Whether the type is one kind of a class, by what the type variable stands for: `Shelf<T>`.
fn kind_of(ty: &Type, v: &str) -> bool {
    let says = |t: &Type| matches!(t, Type::Var(x) if x == v);
    matches!(ty, Type::Class(_, args) if args.iter().any(says)) || ty.parts().iter().any(|t| kind_of(t, v))
}

/// `Pair<?, ?>`, for a value that is known to be a `Pair<String, Integer>`: that.
fn known(ty: Type, from: &Type) -> Type {
    let base =
        |t: &Type| if let Type::Class(n, _) = t { n.split('<').next().map(str::to_string) } else { None };
    let same = match (&ty, from) {
        (Type::Class(..), _) => base(&ty) == base(from),
        (Type::Array(_), Type::Array(_)) | (Type::List(_), Type::List(_)) => true,
        _ => false,
    };
    if same && hollow(&ty) { from.clone() } else { ty }
}

impl<'a> Specializer<'a> {
    fn ty(&mut self, t: &Type, subst: &Subst) -> Type {
        match t {
            Type::Var(v) => subst.get(v).cloned().unwrap_or(Type::Any),
            Type::Class(n, args) => {
                let args: Vec<Type> = args.iter().map(|a| self.ty(a, subst)).collect();
                Type::Class(self.class(n, &args), Vec::new())
            }
            other => other.map(&mut |t| self.ty(t, subst)),
        }
    }

    fn class(&mut self, name: &str, args: &[Type]) -> String {
        let count = self.source.get(name).map_or(0, |c| c.params.len());
        let missing = vec![Type::Any; count.saturating_sub(args.len())];
        let args = [args, &missing].concat();
        let args = self.same.get(&key(name, &args)).cloned().unwrap_or(args);
        let k = key(name, &args);
        if self.out.classes.contains_key(&k) {
            return k;
        }
        let Some((&name, &c)) = self.source.get_key_value(name) else {
            return k;
        };
        let subst: Subst = c.params.iter().cloned().zip(args.iter().cloned()).collect();
        self.origin.insert(k.clone(), (name, subst.clone()));
        self.out.kinds.insert(k.clone(), (name.to_string(), args.clone()));
        let shell = Class {
            name: k.clone(),
            params: Vec::new(),
            supers: Vec::new(),
            fields: Vec::new(),
            methods: Vec::new(),
            constants: Vec::new(),
            ..c.clone()
        };
        self.out.classes.insert(k.clone(), shell);
        self.out.declared.extend(c.methods.iter().map(|m| (k.clone(), m.name.clone())));
        if c.absent {
            self.out.created.insert(k.clone());
        }
        let mut supers: Vec<Type> = c.supers.iter().map(|s| self.ty(s, &subst)).collect();
        let above = self.wide.get(name).cloned().unwrap_or_default();
        let is_wide = above.iter().any(|(n, _)| *n == k);
        let covering = above.into_iter().filter(|(n, of)| {
            *n != k && (covers(&self.out, of, &args) || crate::narrower::narrower(&self.out, &args, of))
        });
        for (_, of) in &covering.collect::<Vec<_>>() {
            supers.push(Type::Class(self.class(name, of), Vec::new()));
        }
        let fields = c
            .fields
            .iter()
            .filter(|f| !f.is_static && !is_wide)
            .map(|f| Field { ty: self.ty(&f.ty, &subst), init: None, ..f.clone() })
            .collect();
        let closed = self.out.classes.get_mut(&k).expect("just made");
        closed.supers = supers;
        closed.fields = fields;
        if c.kind == ClassKind::Enum {
            for constant in &c.constants {
                let class = constant.class.as_ref().map(|b| self.class(b, &[]));
                let made = class.clone().unwrap_or_else(|| k.clone());
                self.create(&made);
                self.reach(&k, &constant.ctor, &[]);
                let args = constant.args.iter().map(|a| self.expr(a, &subst, &k)).collect();
                let ctor = match &class {
                    Some(body) if self.fills(body) => {
                        let name = format!("{} of {body}", constant.ctor);
                        self.bodies.push((k.clone(), body.clone(), constant.ctor.clone(), name.clone()));
                        name
                    }
                    _ => constant.ctor.clone(),
                };
                let constant = Constant { class, args, ctor, ..constant.clone() };
                self.out.classes.get_mut(&k).expect("made above").constants.push(constant);
            }
        }
        k
    }

    /// Whether the class stands for several kinds of one in the source.
    fn is_wide(&self, class: &str) -> bool {
        self.origin
            .get(class)
            .and_then(|(source, _)| self.wide.get(*source))
            .is_some_and(|all| all.iter().any(|(n, _)| n == class))
    }

    /// Gives the class a method for a field: what stands for several kinds of a class has none itself.
    fn reads(&mut self, class: &str, name: &str) {
        let Some(owner) = self.out.declaring(class, name).map(str::to_string) else { return };
        let field = self.out.classes[&owner].fields.iter().find(|f| f.name == name).expect("it declares it");
        let ty = field.ty.clone();
        let this = Type::Class(owner.clone(), Vec::new());
        self.next += 2;
        let obj = Box::new(Expr { id: self.next - 1, ty: this, line: 0, kind: ExprKind::This });
        let kind = ExprKind::Field { obj, class: owner.clone(), name: name.to_string() };
        let value = Expr { id: self.next, ty: ty.clone(), line: 0, kind };
        let method = Method {
            name: format!("{name}{READS}"),
            short: name.to_string(),
            kind: MethodKind::Instance,
            params: Vec::new(),
            ret: ty,
            body: Some(vec![Stmt { line: 0, kind: StmtKind::Return(Some(value)) }]),
            tparams: Vec::new(),
            tests: Vec::new(),
            line: 0,
        };
        self.out.methods.insert((owner, method.name.clone()), method);
    }

    /// Notes what the methods without code say of values of any kind: what overrides them can say more.
    fn say_widely(&mut self) {
        let mut saying: HashMap<String, Vec<String>> = HashMap::new();
        for (class, name) in &self.out.declared {
            saying.entry(name.clone()).or_default().push(class.clone());
        }
        let calls: BTreeSet<(String, Vec<Type>)> =
            self.virtual_calls.iter().map(|(_, name, targs)| (name.clone(), targs.clone())).collect();
        for (name, targs) in calls {
            for class in saying.get(&name).into_iter().flatten() {
                let Some(m) = self.method_of(class, &name).filter(|m| m.body.is_none()) else { continue };
                let mut subst = self.origin[class].1.clone();
                subst.extend(m.tparams.iter().cloned().zip(targs.iter().cloned()));
                let mut m = Method { name: key(&name, &targs), tparams: Vec::new(), ..m.clone() };
                m.ret = self.ty(&m.ret, &subst);
                m.params.iter_mut().for_each(|q| q.ty = self.ty(&q.ty, &subst));
                let wide = matches!(m.ret, Type::Any | Type::List(_) | Type::Str)
                    || m.params.iter().any(|q| q.ty == Type::Any);
                if wide && m.kind == MethodKind::Instance {
                    self.out.methods.entry((class.clone(), m.name.clone())).or_insert(m);
                }
            }
        }
        for (class, name, _) in self.virtual_calls.clone() {
            if let Some(field) = name.strip_suffix(READS) {
                let read = Method {
                    name: name.clone(),
                    short: field.to_string(),
                    kind: MethodKind::Instance,
                    params: Vec::new(),
                    ret: Type::Any,
                    body: None,
                    tparams: Vec::new(),
                    tests: Vec::new(),
                    line: 0,
                };
                self.out.methods.insert((class, name), read);
            }
        }
    }

    /// The text of an object whose class does not say it is the name of its class.
    fn name_objects(&mut self) {
        for c in self.out.created.clone() {
            let class = &self.out.classes[&c];
            if class.absent {
                continue;
            }
            let constant = class.supers.iter().any(
                |s| matches!(s, Type::Class(n, _) if self.out.classes.get(n).is_some_and(|k| k.kind == ClassKind::Enum)),
            );
            if matches!(class.kind, ClassKind::Enum | ClassKind::Exception)
                || constant
                || self.out.implementation(&c, "toString/0").is_some()
            {
                continue;
            }
            let name = crate::simplify::simple(class.source.as_ref().unwrap_or(&class.name)).to_string();
            self.next += 1;
            let text = Expr { id: self.next, ty: Type::Str, line: 0, kind: ExprKind::Str(name) };
            let made = Method {
                name: "toString/0".into(),
                short: "toString".into(),
                kind: MethodKind::Instance,
                params: Vec::new(),
                ret: Type::Str,
                body: Some(vec![Stmt { line: 0, kind: StmtKind::Return(Some(text)) }]),
                tparams: Vec::new(),
                tests: Vec::new(),
                line: 0,
            };
            self.out.methods.insert((c, made.name.clone()), made);
        }
    }

    /// Whether the class gives fields of its own their first values.
    fn fills(&self, class: &str) -> bool {
        let source = self.source[self.origin[class].0];
        source.fields.iter().any(|f| !f.is_static && f.init.is_some())
            || source.methods.iter().any(|m| m.name == "<fields>")
    }

    /// The constructor of an enum's constant that has a body: the enum's, then the body's fields.
    fn body_constructor(&mut self, of: &str, body: &str, ctor: &str, name: String) -> Result<(), String> {
        let Some(m) = self.method_of(of, ctor).cloned() else { return Ok(()) };
        let subst = Subst::new();
        let params: Vec<Param> =
            m.params.iter().map(|p| Param { name: p.name.clone(), ty: self.ty(&p.ty, &subst) }).collect();
        self.locals = params.iter().map(|p| (p.name.clone(), p.ty.clone())).collect();
        self.changing.clear();
        let args = m
            .params
            .iter()
            .map(|p| Expr { id: 0, ty: p.ty.clone(), line: m.line, kind: ExprKind::Local(p.name.clone()) })
            .collect();
        let on = Type::Class(self.origin[of].0.to_string(), Vec::new());
        let calls = StmtKind::Construct { on, ctor: ctor.to_string(), args };
        let whole = [calls, StmtKind::Fields].map(|kind| Stmt { line: m.line, kind }).to_vec();
        let mut names = 0;
        let made = Method { body: Some(whole), ..m };
        let filled = self.constructor(body, &made, &subst, &mut names)?;
        let closed = Method { name: name.clone(), params, body: Some(filled), ..made };
        self.out.methods.insert((of.to_string(), name), closed);
        Ok(())
    }

    fn create(&mut self, class: &str) {
        if self.out.created.insert(class.to_string()) {
            // The generator writes only those that something does ask for.
            for m in ASKED {
                self.virtual_calls.insert((class.to_string(), m.to_string(), Vec::new()));
            }
            // What an exception says of itself is part of what it is made with.
            if self.out.classes.get(class).is_some_and(|c| c.kind == ClassKind::Exception)
                && self.implementation(class, "getMessage/0").is_some()
            {
                self.virtual_calls.insert((class.to_string(), "getMessage/0".into(), Vec::new()));
            }
            self.statics_of(class);
        }
    }

    /// Every object has a version of every method that is called on its type. A front end that left
    /// one out would have the call go to another object's version.
    fn complete(&self) -> Result<(), String> {
        let kin = self.out.kin.clone().unwrap_or_default();
        for (class, method, _) in &self.virtual_calls {
            if ASKED.contains(&method.as_str()) {
                continue;
            }
            for c in kin.made.get(class).into_iter().flatten() {
                if self.implementation(c, method).is_none() {
                    return Err(format!("{c} has no version of {method}, which is called on {class}"));
                }
            }
        }
        Ok(())
    }

    fn method_of(&self, class: &str, method: &str) -> Option<&'a Method> {
        let (source, _) = self.origin.get(class)?;
        self.source[source].methods.iter().find(|m| m.name == method)
    }

    fn implementation(&self, class: &str, method: &str) -> Option<String> {
        if self.method_of(class, method).is_some_and(|m| m.body.is_some()) {
            return Some(class.to_string());
        }
        if self.out.methods.contains_key(&(class.to_string(), method.to_string())) {
            return Some(class.to_string());
        }
        let supers: Vec<String> = self.out.supers(class).map(str::to_string).collect();
        let given = supers.iter().filter_map(|s| self.implementation(s, method));
        given.reduce(
            |first, other| {
                if other != first && self.out.extends(&other, &first) { other } else { first }
            },
        )
    }

    fn reach(&mut self, class: &str, method: &str, targs: &[Type]) {
        let item = (class.to_string(), method.to_string(), targs.to_vec());
        if self.reached.insert(item.clone()) {
            self.work.push(item);
        }
    }

    /// The statics of a class, and what they need, come into the program with the class's first use.
    fn statics_of(&mut self, class: &str) {
        if !self.statics_of.insert(class.to_string()) {
            return;
        }
        let Some((source, _)) = self.origin.get(class) else { return };
        for f in self.source[source].fields.iter().filter(|f| f.is_static && f.ty == Type::Void) {
            self.static_field(class, &f.name);
        }
    }

    fn static_field(&mut self, class: &str, name: &str) {
        self.statics_of(class);
        if !self.statics.insert((class.to_string(), name.to_string())) {
            return;
        }
        let Some((source, _)) = self.origin.get(class).cloned() else { return };
        let Some(f) = self.source[source].fields.iter().find(|f| f.is_static && f.name == name) else {
            return;
        };
        // That it has nothing at first goes without saying.
        let init = f.init.as_ref().filter(|e| f.ty.is_prim() || !matches!(e.kind, ExprKind::Null));
        let init = init.map(|e| self.expr(e, &Subst::new(), class));
        let ty = self.ty(&f.ty, &Subst::new());
        self.out.statics.push(Static {
            class: class.into(),
            name: name.into(),
            ty,
            init,
            is_final: f.is_final,
        });
    }

    /// The static `e` that is asked for as the type: `(List<A>) EMPTY`, where that is a `List<Object>`.
    /// Each kind has a static of its own, with an object of that kind.
    fn of_its_kind(&mut self, e: &Expr, ty: &Type) -> Option<Expr> {
        let (class, name) = crate::any_kind::named(e)?;
        let Type::Class(to, _) = ty else { return None };
        let (kind, args) = self.out.kinds.get(to).filter(|k| !k.1.is_empty())?.clone();
        if args.iter().any(Type::vague) {
            return None;
        }
        let f =
            self.source.get(class)?.fields.iter().find(|f| f.is_static && f.is_final && f.name == name)?;
        let init = f.init.as_ref()?;
        let (ExprKind::New { ctor, args: given }, Type::Class(made, held)) = (&init.kind, &init.ty) else {
            return None;
        };
        let of = *self.source.get(made.as_str())?;
        let vars: Vec<Type> = of.params.iter().cloned().map(Type::Var).collect();
        let shown = self.args_above(made, vars.clone(), &kind)?;
        // What the class has to be a kind of to be one of these.
        let mut subst = Subst::new();
        for (said, own) in shown.iter().zip(&args) {
            match said {
                Type::Var(v) => {
                    if subst.insert(v.clone(), own.clone()).is_some_and(|other| other != *own) {
                        return None;
                    }
                }
                said if self.ty(said, &Subst::new()) == *own => {}
                _ => return None,
            }
        }
        let own: Vec<Type> = held.iter().map(|t| self.ty(t, &Subst::new())).collect();
        if vars.iter().enumerate().all(|(i, v)| own.get(i).unwrap_or(&Type::Any) == &self.ty(v, &subst)) {
            return None;
        }
        let ctor = of.methods.iter().find(|m| m.name == *ctor)?;
        let vague = |t: &Type| crate::any_kind::with(t, &of.params, &vec![Type::Any; vars.len()]) != *t;
        if ctor.params.iter().zip(given).any(|(q, a)| vague(&q.ty) && !matches!(a.kind, ExprKind::Null)) {
            return None;
        }
        let class = self.class(class, &[]);
        let name = key(name, &args);
        if self.statics.insert((class.clone(), name.clone())) {
            self.statics_of(&class);
            let init = Expr { ty: Type::Class(made.clone(), vars), ..init.clone() };
            let init = Some(self.expr(&init, &subst, &class));
            let (class, name) = (class.clone(), name.clone());
            self.out.statics.push(Static { class, name, ty: ty.clone(), init, is_final: true });
        }
        self.next += 1;
        Some(Expr { id: self.next, ty: ty.clone(), line: e.line, kind: ExprKind::Static { class, name } })
    }

    /// What a class with these for its type variables has for those of one above it.
    fn args_above(&self, class: &str, args: Vec<Type>, above: &str) -> Option<Vec<Type>> {
        if class == above {
            return Some(args);
        }
        let c = self.source.get(class)?;
        c.supers.iter().find_map(|s| {
            let Type::Class(n, own) = s else { return None };
            let own = own.iter().map(|t| crate::any_kind::with(t, &c.params, &args)).collect();
            self.args_above(n, own, above)
        })
    }

    fn method(&mut self, class: &str, method: &str, targs: &[Type]) -> Result<(), String> {
        let Some(m) = self.method_of(class, method) else {
            return Ok(());
        };
        let mut subst = self.origin[class].1.clone();
        subst.extend(m.tparams.iter().cloned().zip(targs.iter().cloned()));
        let name = key(method, targs);
        let at = (class.to_string(), name.clone());
        let params: Vec<Param> =
            m.params.iter().map(|p| Param { name: p.name.clone(), ty: self.ty(&p.ty, &subst) }).collect();
        self.locals = params.iter().map(|p| (p.name.clone(), p.ty.clone())).collect();
        self.changing.clear();
        let changing = &mut self.changing;
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if let ExprKind::Assign { target, .. } = &e.kind
                    && let ExprKind::Local(n) = &target.kind
                {
                    changing.insert(n.clone());
                }
            },
            &mut |_| {},
        );
        let ret = self.ty(&m.ret, &subst);
        let body = match (&m.body, m.kind) {
            (Some(_), MethodKind::Ctor) => {
                let mut names = 0;
                let mut body = self.constructor(class, m, &subst, &mut names)?;
                crate::construct::counted(&mut body);
                Some(body)
            }
            (Some(b), _) => Some(self.stmts(b, &subst, class)),
            (None, _) => None,
        };
        self.statics_of(class);
        let tests = m.tests.iter();
        let tests = tests.map(|q| Param { ty: self.ty(&q.ty, &subst), ..q.clone() }).collect();
        let closed = Method {
            name,
            short: m.short.clone(),
            kind: m.kind,
            params,
            ret,
            body,
            tparams: Vec::new(),
            tests,
            line: m.line,
        };
        self.out.methods.insert(at, closed);
        Ok(())
    }

    /// A constructor's whole body: the constructor it calls first, with its parameters as locals,
    /// the fields' first values, then its own code.
    fn constructor(
        &mut self,
        class: &str,
        m: &Method,
        subst: &Subst,
        names: &mut u32,
    ) -> Result<Vec<Stmt>, String> {
        let mut out = Vec::new();
        for s in m.body.iter().flatten() {
            match &s.kind {
                StmtKind::Construct { on, ctor, args } => {
                    let Type::Class(on, _) = self.ty(on, subst) else { continue };
                    let args: Vec<Expr> = args.iter().map(|a| self.expr(a, subst, class)).collect();
                    let Some(target) = self.method_of(&on, ctor).cloned() else {
                        // A library exception's: its message and cause.
                        out.push(Stmt {
                            line: s.line,
                            kind: StmtKind::Construct {
                                on: Type::Class(on, Vec::new()),
                                ctor: ctor.clone(),
                                args,
                            },
                        });
                        continue;
                    };
                    let inner = self.origin[&on].1.clone();
                    let outer = std::mem::take(&mut self.locals);
                    let mut body = self.constructor(&on, &target, &inner, names)?;
                    self.locals = outer;
                    *names += 1;
                    let mut renames = HashMap::new();
                    let mut lets = Vec::new();
                    for (p, a) in target.params.iter().zip(args) {
                        let assigned = assigns(&body, &p.name);
                        let simple = matches!(
                            a.kind,
                            ExprKind::Local(_)
                                | ExprKind::Int(_)
                                | ExprKind::Float(_)
                                | ExprKind::Str(_)
                                | ExprKind::Bool(_)
                                | ExprKind::Char(_)
                                | ExprKind::Null
                                | ExprKind::Enum { .. }
                        );
                        let view = matches!(&a.kind, ExprKind::Op(name, args)
                            if name == "list.view" && matches!(args[0].kind, ExprKind::Local(_)));
                        // An array that nothing else has is as good where its one place is.
                        let new = match &a.kind {
                            ExprKind::Items(items) => items.iter().all(crate::infer::pure),
                            ExprKind::NewArray(dims) => dims.iter().all(crate::infer::pure),
                            _ => false,
                        };
                        let once = (new || crate::infer::pure(&a)) && kept_once(&body, &p.name);
                        if (simple || view || once) && !assigned {
                            renames.insert(p.name.clone(), a.kind);
                        } else {
                            let name = format!("{}#s{names}", p.name.split('#').next().unwrap_or(""));
                            let ty = self.ty(&p.ty, &inner);
                            lets.push(Stmt {
                                line: s.line,
                                kind: StmtKind::Let { name: name.clone(), ty, init: Some(a) },
                            });
                            renames.insert(p.name.clone(), ExprKind::Local(name));
                        }
                    }
                    let own = declared(&body);
                    for name in own {
                        let base = name.split('#').next().unwrap_or("");
                        renames.insert(name.clone(), ExprKind::Local(format!("{base}#c{names}")));
                    }
                    rename(&mut body, &renames);
                    out.append(&mut lets);
                    out.append(&mut body);
                }
                StmtKind::Fields => {
                    let source = self.source[self.origin[class].0];
                    let code = source.methods.iter().find(|m| m.name == "<fields>");
                    let code = code.and_then(|m| m.body.as_deref()).unwrap_or_default();
                    let mut ran = 0;
                    // `Node head = null;` says no more than `Node head;`, unless the constructor of
                    // the class above could have given it something.
                    let first = !source.supers.iter().any(|t| {
                        matches!(t, Type::Class(c, _) if self.source.get(c.as_str()).is_some_and(|c| c.kind != ClassKind::Interface))
                    });
                    for f in source.fields.iter().filter(|f| !f.is_static) {
                        if let Some(init) = f.init.as_ref().filter(|e| !first || !is_default(e)) {
                            if f.at > ran {
                                out.extend(self.stmts(&code[ran..f.at], subst, class));
                                ran = f.at;
                            }
                            let ty = self.ty(&f.ty, subst);
                            let value = self.expr(init, subst, class);
                            out.push(self.assign_field(class, &f.name, ty, value, s.line));
                        }
                    }
                    out.extend(self.stmts(&code[ran..], subst, class));
                }
                _ => {
                    let s = self.stmt(s, subst, class);
                    out.push(s);
                }
            }
        }
        Ok(out)
    }

    fn assign_field(&mut self, class: &str, name: &str, ty: Type, value: Expr, line: u32) -> Stmt {
        let mut e = |ty: Type, kind| {
            self.next += 1;
            Expr { id: self.next, ty, line, kind }
        };
        let this = e(Type::Class(class.to_string(), Vec::new()), ExprKind::This);
        let field = ExprKind::Field { obj: Box::new(this), class: class.to_string(), name: name.to_string() };
        let target = e(ty.clone(), field);
        let assign = e(ty, ExprKind::Assign { target: Box::new(target), value: Box::new(value) });
        Stmt { line, kind: StmtKind::Expr(assign) }
    }

    fn stmts(&mut self, body: &[Stmt], subst: &Subst, class: &str) -> Vec<Stmt> {
        body.iter().map(|s| self.stmt(s, subst, class)).collect()
    }

    fn stmt(&mut self, s: &Stmt, subst: &Subst, class: &str) -> Stmt {
        let kind = match &s.kind {
            StmtKind::Let { name, ty, init } => {
                let init = init.as_ref().map(|e| self.expr(e, subst, class));
                let mut ty = self.ty(ty, subst);
                if let Some(e) = &init
                    && hollow(&ty)
                    && !self.changing.contains(name)
                    && e.ty != Type::Null
                {
                    ty = if e.ty.is_prim() { Type::Boxed(Box::new(e.ty.clone())) } else { e.ty.clone() };
                }
                if let Some(e) = &init
                    && self.held(&ty, &e.ty)
                    && !self.changing.contains(name)
                {
                    ty = e.ty.clone();
                }
                self.locals.insert(name.clone(), ty.clone());
                StmtKind::Let { name: name.clone(), ty, init }
            }
            StmtKind::Expr(e) => StmtKind::Expr(self.expr(e, subst, class)),
            StmtKind::Throw(e) => StmtKind::Throw(self.expr(e, subst, class)),
            StmtKind::Yield(e) => StmtKind::Yield(self.expr(e, subst, class)),
            StmtKind::Return(e) => StmtKind::Return(e.as_ref().map(|e| self.expr(e, subst, class))),
            StmtKind::If { c, t, e } => StmtKind::If {
                c: self.expr(c, subst, class),
                t: self.stmts(t, subst, class),
                e: self.stmts(e, subst, class),
            },
            StmtKind::Loop { label, cond, update, body, after } => StmtKind::Loop {
                label: label.clone(),
                cond: cond.as_ref().map(|e| self.expr(e, subst, class)),
                update: self.stmts(update, subst, class),
                body: self.stmts(body, subst, class),
                after: *after,
            },
            StmtKind::Each { label, name, ty, over, body } => {
                let over = self.expr(over, subst, class);
                let mut ty = self.ty(ty, subst);
                if hollow(&ty)
                    && let Some(t) = over.ty.parts().into_iter().next()
                {
                    ty = t;
                }
                self.locals.insert(name.clone(), ty.clone());
                let body = self.stmts(body, subst, class);
                StmtKind::Each { label: label.clone(), name: name.clone(), ty, over, body }
            }
            StmtKind::Block(body) => StmtKind::Block(self.stmts(body, subst, class)),
            StmtKind::Labeled { label, body } => {
                StmtKind::Labeled { label: label.clone(), body: self.stmts(body, subst, class) }
            }
            StmtKind::Try { resources, body, catches, last } => StmtKind::Try {
                resources: resources
                    .iter()
                    .map(|r| Resource {
                        name: r.name.clone(),
                        ty: self.ty(&r.ty, subst),
                        init: self.expr(&r.init, subst, class),
                        close: self.expr(&r.close, subst, class),
                    })
                    .collect(),
                body: self.stmts(body, subst, class),
                catches: catches
                    .iter()
                    .map(|c| Catch {
                        classes: c.classes.iter().map(|n| self.class(n, &[])).collect(),
                        name: c.name.clone(),
                        ty: self.ty(&c.ty, subst),
                        body: self.stmts(&c.body, subst, class),
                    })
                    .collect(),
                last: self.stmts(last, subst, class),
            },
            StmtKind::Construct { .. } | StmtKind::Break(_) | StmtKind::Continue(_) | StmtKind::Fields => {
                s.kind.clone()
            }
        };
        Stmt { line: s.line, kind }
    }

    fn exprs(&mut self, args: &[Expr], subst: &Subst, class: &str) -> Vec<Expr> {
        args.iter().map(|a| self.expr(a, subst, class)).collect()
    }

    fn pat(&mut self, p: &Pat, subst: &Subst, class: &str) -> Pat {
        match p {
            Pat::Const(Expr { kind: ExprKind::Op(name, args), .. }) if name == "label" => {
                let value = self.expr(&args[0], subst, class);
                if let ExprKind::Static { class, name } = self.expr(&args[1], subst, class).kind {
                    self.out.labels.insert(value.id, (class, name));
                }
                Pat::Const(value)
            }
            Pat::Const(e) => Pat::Const(self.expr(e, subst, class)),
            Pat::Type { class, bind } => Pat::Type { class: self.ty(class, subst), bind: bind.clone() },
            Pat::Record { class: c, fields, subs } => Pat::Record {
                class: self.ty(c, subst),
                fields: fields.clone(),
                subs: subs.iter().map(|p| self.pat(p, subst, class)).collect(),
            },
            other => other.clone(),
        }
    }

    fn expr(&mut self, e: &Expr, subst: &Subst, class: &str) -> Expr {
        if let ExprKind::Op(name, args) = &e.kind
            && name == "needed"
        {
            let out = self.expr(&args[0], subst, class);
            let mut at = &out;
            loop {
                self.out.needed.insert(at.id);
                let ExprKind::Cast(inner) = &at.kind else { break };
                at = inner;
            }
            return out;
        }
        if let ExprKind::Op(name, args) = &e.kind
            && name == crate::found::FIRST
        {
            let object = self.expr(&args[0], subst, class);
            self.next += 1;
            let ty = object.ty.clone();
            return Expr { id: self.next, ty, line: e.line, kind: ExprKind::Op(name.clone(), vec![object]) };
        }
        let mut ty = self.ty(&e.ty, subst);
        let b = |s: &mut Self, e: &Expr| Box::new(s.expr(e, subst, class));
        let kind = match &e.kind {
            ExprKind::Local(n) if self.locals.get(n).is_some_and(|t| self.held(&ty, t)) => {
                self.next += 1;
                return Expr {
                    id: self.next,
                    ty: self.locals[n].clone(),
                    line: e.line,
                    kind: e.kind.clone(),
                };
            }
            ExprKind::Local(n) if hollow(&ty) => {
                self.next += 1;
                // A test can have told more of it than it was declared with.
                let ty = match self.locals.get(n) {
                    Some(t) if !matches!(ty, Type::Class(..)) || self.above(t, &ty).is_some() => t.clone(),
                    _ => ty,
                };
                return Expr { id: self.next, ty, line: e.line, kind: e.kind.clone() };
            }
            ExprKind::Field { obj, class: _, name } => {
                let obj = b(self, obj);
                let on = match &obj.ty {
                    Type::Class(n, _) => self.out.declaring(n, name).map(str::to_string),
                    _ => None,
                };
                let on = on.unwrap_or_else(|| match &obj.ty {
                    Type::Class(n, _) => n.clone(),
                    _ => String::new(),
                });
                if self.is_wide(&on) {
                    let method = format!("{name}{READS}");
                    self.virtual_calls.insert((on.clone(), method.clone(), Vec::new()));
                    self.next += 1;
                    let kind = ExprKind::Call {
                        class: on,
                        on: None,
                        method,
                        recv: Some(obj),
                        args: Vec::new(),
                        direct: false,
                        targs: Vec::new(),
                    };
                    return Expr { id: self.next, ty, line: e.line, kind };
                }
                if hollow(&ty)
                    && let Some(f) =
                        self.out.classes.get(&on).and_then(|c| c.fields.iter().find(|f| f.name == *name))
                {
                    ty = f.ty.clone();
                }
                ExprKind::Field { obj, class: on, name: name.clone() }
            }
            ExprKind::Static { class: c, name } => {
                let c = self.class(c, &[]);
                self.static_field(&c, name);
                ExprKind::Static { class: c, name: name.clone() }
            }
            ExprKind::Enum { class: c, name } => {
                ExprKind::Enum { class: self.class(c, &[]), name: name.clone() }
            }
            ExprKind::Index { array, index } => {
                ExprKind::Index { array: b(self, array), index: b(self, index) }
            }
            ExprKind::Assign { target, value } => {
                ExprKind::Assign { target: b(self, target), value: b(self, value) }
            }
            ExprKind::Update { target, op, value, at, post } => {
                let target = b(self, target);
                if matches!(target.ty, Type::Boxed(_)) {
                    // What is counted on has to be there.
                    self.out.needed.insert(target.id);
                }
                let value = b(self, value);
                ExprKind::Update { target, op: *op, value, at: at.clone(), post: *post }
            }
            ExprKind::Unary { op, e } => ExprKind::Unary { op: *op, e: b(self, e) },
            ExprKind::Binary { op, l, r } => ExprKind::Binary { op: *op, l: b(self, l), r: b(self, r) },
            ExprKind::Logic { and, l, r } => ExprKind::Logic { and: *and, l: b(self, l), r: b(self, r) },
            ExprKind::Cond { c, t, e } => ExprKind::Cond { c: b(self, c), t: b(self, t), e: b(self, e) },
            ExprKind::Cast(e) => {
                if let Some(own) = self.of_its_kind(e, &ty) {
                    return own;
                }
                let e = b(self, e);
                ty = known(ty, &e.ty);
                match e.kind {
                    // `(T[]) new Object[n]` is an array of what stands for `T` from the start.
                    ExprKind::NewArray(dims) if matches!(ty, Type::Array(_)) => ExprKind::NewArray(dims),
                    kind => ExprKind::Cast(Box::new(Expr { kind, ..*e })),
                }
            }
            ExprKind::Is { e, class: c } => {
                let e = b(self, e);
                let class = known(self.ty(c, subst), &e.ty);
                ExprKind::Is { e, class }
            }
            ExprKind::Call { class: owner, on, method, recv, args, direct, targs } => {
                let recv = recv.as_ref().map(|r| b(self, r));
                let args = self.exprs(args, subst, class);
                let (owner, method) = match (&recv, &args[..]) {
                    (None, [r]) => self.for_container(owner, method, &r.ty).unwrap_or((owner, method)),
                    _ => (owner, method),
                };
                let asked = match (&recv, &args[..]) {
                    (Some(r), _) => Some((&**r, owner, method)),
                    (None, [r]) => self.asks(owner, method).map(|(c, m)| (r, c, m)),
                    _ => None,
                };
                if let Some((r, on, method)) = asked
                    && !matches!(r.ty, Type::Class(..) | Type::Any)
                    && let Some(op) = self.containers.get(on).and_then(|ops| ops.get(method))
                {
                    let ty = match (&r.ty.parts()[..], &ty) {
                        ([of, ..], Type::Class(..)) => Type::Iter(Box::new(of.clone())),
                        ([of, ..], Type::Any) => of.clone(),
                        _ => ty,
                    };
                    let kind = ExprKind::Op(op.clone(), recv.map(|r| *r).into_iter().chain(args).collect());
                    self.next += 1;
                    return Expr { id: self.next, ty, line: e.line, kind };
                }
                let mut targs: Vec<Type> = targs.iter().map(|t| self.ty(t, subst)).collect();
                if let Some(m) =
                    self.source.get(owner.as_str()).and_then(|c| c.methods.iter().find(|m| m.name == *method))
                {
                    // `Streams.of(values)` for `Object[] values` that are known to be texts.
                    for (v, t) in m.tparams.iter().zip(&mut targs).filter(|(_, t)| **t == Type::Any) {
                        let mut found =
                            m.params.iter().zip(&args).filter_map(|(p, a)| self.find(&p.ty, v, &a.ty));
                        if let Some(first) = found.next()
                            && found.all(|t| t == first)
                        {
                            *t = first;
                        }
                    }
                    let found = |g: &Self, v: &str| {
                        let found = m.params.iter().zip(&args).find_map(|(p, a)| g.find(&p.ty, v, &a.ty));
                        let found = found.unwrap_or(Type::Any);
                        // A `Shelf<Book>` is no `Shelf<Thing>`.
                        if m.params.iter().any(|p| kind_of(&p.ty, v)) { found } else { g.widest(found) }
                    };
                    for v in m.tparams.iter().skip(targs.len()) {
                        targs.push(found(self, v));
                    }
                    // Where the source has a `?`, the arguments can say more.
                    let mut said = false;
                    for (t, v) in targs.iter_mut().zip(&m.tparams).filter(|(t, _)| **t == Type::Null) {
                        *t = found(self, v);
                        said = true;
                    }
                    if said && hollow(&ty) && m.kind == MethodKind::Static {
                        let subst = m.tparams.iter().cloned().zip(targs.iter().cloned()).collect();
                        ty = self.ty(&m.ret, &subst);
                    }
                }
                let on = match on {
                    Some(t) => match self.ty(t, subst) {
                        on @ Type::Class(..) if hollow(&on) => {
                            let from = recv.as_ref().and_then(|r| self.above(&r.ty, &on));
                            let Type::Class(n, _) = from.unwrap_or(on) else { unreachable!("a class above") };
                            n
                        }
                        Type::Class(n, _) => n,
                        _ => self.class(owner, &[]),
                    },
                    None => self.class(owner, &[]),
                };
                if hollow(&ty)
                    && let Some(m) = self.method_of(&on, method)
                    && let Some((_, held)) = self.origin.get(&on)
                {
                    let (ret, mut held) = (m.ret.clone(), held.clone());
                    held.extend(m.tparams.iter().cloned().zip(targs.iter().cloned()));
                    ty = self.ty(&ret, &held);
                }
                if recv.is_none() || *direct {
                    let target = if *direct {
                        self.implementation(&on, method).unwrap_or(on.clone())
                    } else {
                        on.clone()
                    };
                    self.reach(&target, method, &targs);
                    self.statics_of(&target);
                    let kind = ExprKind::Call {
                        class: target,
                        on: None,
                        method: key(method, &targs),
                        recv,
                        args,
                        direct: true,
                        targs: Vec::new(),
                    };
                    self.next += 1;
                    return Expr { id: self.next, ty, line: e.line, kind };
                }
                self.virtual_calls.insert((on.clone(), method.clone(), targs.clone()));
                let method = key(method, &targs);
                ExprKind::Call { class: on, on: None, method, recv, args, direct: false, targs: Vec::new() }
            }
            ExprKind::New { ctor, args } => {
                let args = self.exprs(args, subst, class);
                if let Type::Class(c, _) = &ty {
                    self.create(c);
                    self.reach(c, ctor, &[]);
                }
                ExprKind::New { ctor: ctor.clone(), args }
            }
            ExprKind::Lambda { params, body, method: None } => ExprKind::Lambda {
                params: params
                    .iter()
                    .map(|p| Param { name: p.name.clone(), ty: self.ty(&p.ty, subst) })
                    .collect(),
                body: self.stmts(body, subst, class),
                method: None,
            },
            ExprKind::Lambda { params, body, method: Some(method) } => {
                return self.object(e, &ty, params, body, method, subst, class);
            }
            // A tree has the order that its elements have by themselves.
            ExprKind::Op(name, args)
                if matches!(name.as_str(), "set.new_tree_by" | "map.new_tree_by") && natural(&args[0]) =>
            {
                ExprKind::Op(name.trim_end_matches("_by").into(), Vec::new())
            }
            // A function that is called where it stands has what it is given there.
            ExprKind::Op(name, args)
                if name == "call"
                    && matches!(&args[0].kind, ExprKind::Lambda { params, method: None, .. } if params.len() + 1 == args.len()) =>
            {
                let given = self.exprs(&args[1..], subst, class);
                let ExprKind::Lambda { params, body, .. } = &args[0].kind else { unreachable!("a function") };
                let mut own = Vec::new();
                for (q, a) in params.iter().zip(&given) {
                    let mut ty = self.ty(&q.ty, subst);
                    if hollow(&ty)
                        && !self.changing.contains(&q.name)
                        && a.ty != Type::Null
                        && !a.ty.is_prim()
                    {
                        ty = a.ty.clone();
                    }
                    self.locals.insert(q.name.clone(), ty.clone());
                    own.push(Param { name: q.name.clone(), ty });
                }
                let body = self.stmts(body, subst, class);
                let ret = match self.ty(&args[0].ty, subst) {
                    Type::Fn(_, ret) => ret,
                    _ => Box::new(ty.clone()),
                };
                let ty = Type::Fn(own.iter().map(|q| q.ty.clone()).collect(), ret);
                let kind = ExprKind::Lambda { params: own, body, method: None };
                self.next += 1;
                let function = Expr { id: self.next, ty, line: args[0].line, kind };
                ExprKind::Op(name.clone(), std::iter::once(function).chain(given).collect())
            }
            // `type.cast(x)` is tested, whatever the type variable stands for.
            ExprKind::Op(name, args) if name == "class.cast" => ExprKind::Cast(b(self, &args[0])),
            // `Array.newInstance(items.getClass().getComponentType(), n)`: one like `items`.
            ExprKind::Op(name, args) if name == "array.like" => {
                let mut args = self.exprs(args, subst, class);
                if matches!(args[0].ty, Type::Array(_)) && crate::infer::pure(&args[0]) {
                    ty = args.remove(0).ty;
                    ExprKind::NewArray(args)
                } else {
                    ExprKind::Op(name.clone(), args)
                }
            }
            // `x.getClass().isArray()`: the version of the method for what `x` is knows it.
            ExprKind::Op(name, args)
                if name == "class.asked"
                    && matches!(&args[1].kind, ExprKind::Str(asked) if asked == "isArray")
                    && class_of(&args[0]).is_some() =>
            {
                let asked = self.exprs(args, subst, class);
                let of = match class_of(&asked[0]).map(|c| &c.kind) {
                    Some(ExprKind::Op(_, of)) if of[0].ty != Type::Any && crate::infer::pure(&of[0]) => {
                        Some(matches!(of[0].ty, Type::Array(_)))
                    }
                    _ => None,
                };
                of.map_or_else(|| ExprKind::Op(name.clone(), asked), ExprKind::Bool)
            }
            // `getClass().hashCode()` is another number on every run: that of the name does as well.
            ExprKind::Op(name, args) if name == "hash" && class_of(&args[0]).is_some() => {
                let class = self.expr(class_of(&args[0]).expect("a class"), subst, class);
                self.next += 1;
                let named = ExprKind::Op("class.full_name".into(), vec![class]);
                let named = Expr { id: self.next, ty: Type::Str, line: args[0].line, kind: named };
                ExprKind::Op(name.clone(), vec![named])
            }
            // A plain value looks at the other one at once.
            ExprKind::Op(name, args) if name == "compare" && args.len() == 2 => {
                let mut args = self.exprs(args, subst, class);
                let plain = match &args[0].ty {
                    Type::Str | Type::Boxed(_) => true,
                    Type::Class(c, _) => {
                        self.source.get(c.as_str()).is_some_and(|c| c.kind == ClassKind::Enum)
                    }
                    _ => false,
                };
                if plain {
                    self.out.needed.insert(args[1].id);
                    if matches!(args[1].kind, ExprKind::Null) {
                        args[1].ty = args[0].ty.clone();
                    }
                }
                ExprKind::Op(name.clone(), args)
            }
            ExprKind::Op(name, args) => {
                let args = self.exprs(args, subst, class);
                // What only shows a set to others is a set, also where any collection would do.
                if name == "list.view" && matches!((&ty, &args[0].ty), (Type::List(_), Type::Set(_))) {
                    ty = args[0].ty.clone();
                }
                ExprKind::Op(name.clone(), args)
            }
            ExprKind::Concat(args) => ExprKind::Concat(self.exprs(args, subst, class)),
            ExprKind::NewArray(args) => ExprKind::NewArray(self.exprs(args, subst, class)),
            ExprKind::Items(args) => ExprKind::Items(self.exprs(args, subst, class)),
            ExprKind::Match { subject, arms } => ExprKind::Match {
                subject: b(self, subject),
                arms: arms
                    .iter()
                    .map(|a| Arm {
                        pats: a.pats.iter().map(|p| self.pat(p, subst, class)).collect(),
                        guard: a.guard.as_ref().map(|g| self.expr(g, subst, class)),
                        body: self.stmts(&a.body, subst, class),
                    })
                    .collect(),
            },
            other => other.clone(),
        };
        self.next += 1;
        if matches!((&e.kind, &e.ty), (ExprKind::Cast(_), Type::Var(_))) {
            self.out.untested.insert(self.next);
        }
        Expr { id: self.next, ty, line: e.line, kind }
    }

    /// The method that a function calls on its only parameter, if it does nothing else.
    fn asks(&self, class: &str, function: &str) -> Option<(&'a String, &'a String)> {
        let m = self.source.get(class)?.methods.iter().find(|m| m.name == function)?;
        let [Stmt { kind: StmtKind::Return(Some(e)), .. }] = m.body.as_deref()? else { return None };
        let ExprKind::Call { class, method, recv: Some(on), args, .. } = &e.kind else { return None };
        let on = match &on.kind {
            ExprKind::Op(op, of) if op == "needed" => &of[0],
            _ => &**on,
        };
        let own = matches!(&on.kind, ExprKind::Local(n) if m.params.len() == 1 && *n == m.params[0].name);
        (own && args.is_empty() && m.kind == MethodKind::Static).then_some((class, method))
    }

    /// The function that does for a container of the type what the function does for an object of an
    /// interface that containers have, too.
    fn for_container(&self, class: &str, function: &str, given: &Type) -> Option<(&'a String, &'a String)> {
        if matches!(given, Type::Class(..) | Type::Any | Type::Null | Type::Var(_)) {
            return None;
        }
        let own = format!("{class}.{function}");
        let other = self.containers.values().find_map(|ops| ops.get(&own))?;
        let mut all = self.source.values().filter(|c| other.starts_with(c.name.as_str()));
        all.find_map(|c| {
            let name = other[c.name.len()..].strip_prefix('.')?;
            Some((&c.name, &c.methods.iter().find(|m| m.name == name)?.name))
        })
    }

    /// Whether the interface stands for a container that a value of the type is.
    fn held(&self, interface: &Type, from: &Type) -> bool {
        matches!(interface, Type::Class(n, _) if self.out.kinds.get(n).is_some_and(|k| self.containers.contains_key(&k.0)))
            && !matches!(from, Type::Class(..) | Type::Null | Type::Any)
    }

    /// The type that `from` is or extends, of the class that `ty` leaves open: `Shelf<Book>` for
    /// `Shelf<?>` and a `BookShelf`.
    fn above(&self, from: &Type, ty: &Type) -> Option<Type> {
        let (Type::Class(from_, _), Type::Class(to, _)) = (from, ty) else { return None };
        if self.out.kinds.get(from_)?.0 == self.out.kinds.get(to)?.0 {
            return Some(from.clone());
        }
        self.out.classes[from_].supers.iter().find_map(|s| self.above(s, ty))
    }

    /// Finds what the type variable `v` of a parameter's type is in an argument's.
    fn find(&self, param: &Type, v: &str, arg: &Type) -> Option<Type> {
        match (param, arg) {
            (Type::Var(x), a) if x == v => {
                Some(if a.is_prim() { Type::Boxed(Box::new(a.clone())) } else { a.clone() })
            }
            (Type::Class(a, x), Type::Class(b, _)) => {
                // `Shelf<?>` for a `BookShelf`, which extends `Shelf<Book>`.
                let (source, held) = self.out.kinds.get(b)?;
                if source == a {
                    return x.iter().zip(held).find_map(|(p, a)| self.find(p, v, a));
                }
                self.out.classes[b].supers.iter().find_map(|s| self.find(param, v, s))
            }
            (Type::Fn(a, x), Type::Fn(b, y)) => {
                a.iter().zip(b).find_map(|(p, a)| self.find(p, v, a)).or_else(|| self.find(x, v, y))
            }
            (p, a) => {
                let (p, a) = (p.parts(), a.parts());
                p.iter().zip(&a).find_map(|(p, a)| self.find(p, v, a))
            }
        }
    }

    /// The class at the top of a class's line: one version of a method serves the whole line.
    fn widest(&self, t: Type) -> Type {
        let Type::Class(mut n, args) = t else { return t };
        let class = |s: &&str| self.out.classes.get(*s).is_some_and(|c| c.kind == ClassKind::Class);
        loop {
            let up = self.out.supers(&n).find(class).map(str::to_string);
            let Some(up) = up else { break };
            n = up;
        }
        Type::Class(n, args)
    }

    /// A function that stands for an object of one of the program's interfaces: a class of its own,
    /// whose fields are what the function captures. All of them are known, so a call of the
    /// interface is a match over them and needs no pointer to code.
    #[allow(clippy::too_many_arguments)]
    fn object(
        &mut self,
        e: &Expr,
        ty: &Type,
        params: &[Param],
        body: &[Stmt],
        method: &str,
        subst: &Subst,
        class: &str,
    ) -> Expr {
        let Type::Class(interface, _) = ty else { return e.clone() };
        let mut code = self.stmts(body, subst, class);
        let params: Vec<Param> =
            params.iter().map(|p| Param { name: p.name.clone(), ty: self.ty(&p.ty, subst) }).collect();
        let mut own: HashSet<String> = params.iter().map(|p| p.name.clone()).collect();
        own.extend(declared(&code));
        let mut captured: BTreeMap<String, Type> = BTreeMap::new();
        let mut this = None;
        walk(
            &code,
            &mut |e| match &e.kind {
                ExprKind::Local(n) if !own.contains(n) => {
                    captured.insert(n.clone(), e.ty.clone());
                }
                ExprKind::This => this = Some(e.ty.clone()),
                _ => {}
            },
            &mut |_| {},
        );
        self.lambdas += 1;
        let short = self.out.classes[interface].short.clone();
        let called = self.lambda_name(&short, &code, class);
        let name = format!("{interface}$Lambda{}", self.lambdas);
        let own_type = Type::Class(name.clone(), Vec::new());
        let mut fields = Vec::new();
        let mut args = Vec::new();
        let mut field = |n: &str, ty: &Type| {
            fields.push(Field {
                name: n.to_string(),
                ty: ty.clone(),
                is_static: false,
                is_final: true,
                at: 0,
                init: None,
            });
        };
        for (n, t) in &captured {
            let n = n.split('#').next().unwrap_or(n);
            field(n, t);
        }
        if let Some(t) = &this {
            field("outer", t);
        }
        for (n, t) in &captured {
            self.next += 1;
            args.push(Expr { id: self.next, ty: t.clone(), line: e.line, kind: ExprKind::Local(n.clone()) });
        }
        if let Some(t) = &this {
            self.next += 1;
            args.push(Expr { id: self.next, ty: t.clone(), line: e.line, kind: ExprKind::This });
        }
        let mut next = self.next;
        rewrite_stmts(&mut code, &mut |x| {
            let field = match &x.kind {
                ExprKind::Local(n) if captured.contains_key(n) => {
                    n.split('#').next().unwrap_or(n).to_string()
                }
                ExprKind::This => "outer".to_string(),
                _ => return,
            };
            next += 1;
            let obj = Expr { id: next, ty: own_type.clone(), line: x.line, kind: ExprKind::This };
            x.kind = ExprKind::Field { obj: Box::new(obj), class: name.clone(), name: field };
        });
        self.next = next;
        let mut ctor = Vec::new();
        for f in &fields {
            self.next += 1;
            let value =
                Expr { id: self.next, ty: f.ty.clone(), line: e.line, kind: ExprKind::Local(f.name.clone()) };
            ctor.push(self.assign_field(&name, &f.name, f.ty.clone(), value, e.line));
        }
        let ret = self.returned(interface, method, subst);
        let ctor_params = fields.iter().map(|f| Param { name: f.name.clone(), ty: f.ty.clone() }).collect();
        let closed = Class {
            absent: false,
            source: None,
            name: name.clone(),
            short: called,
            kind: ClassKind::Class,
            params: Vec::new(),
            is_abstract: false,
            supers: vec![ty.clone()],
            fields,
            methods: Vec::new(),
            constants: Vec::new(),
            file: String::new(),
            place: u32::MAX / 2 + self.lambdas,
        };
        self.out.classes.insert(name.clone(), closed);
        let m = |name: &str, short: &str, kind, params, ret, body| Method {
            name: name.to_string(),
            short: short.to_string(),
            kind,
            params,
            ret,
            body: Some(body),
            tparams: Vec::new(),
            tests: Vec::new(),
            line: e.line,
        };
        let short = method.split('/').next().unwrap_or(method);
        let init = m("<init>", "new", MethodKind::Ctor, ctor_params, own_type.clone(), ctor);
        self.out.methods.insert((name.clone(), "<init>".to_string()), init);
        let run = m(method, short, MethodKind::Instance, params, ret, code);
        self.out.methods.insert((name.clone(), method.to_string()), run);
        self.create(&name);
        self.next += 1;
        Expr {
            id: self.next,
            ty: own_type,
            line: e.line,
            kind: ExprKind::New { ctor: "<init>".into(), args },
        }
    }

    /// What the class of such an object is called: like the one method that it asks, `AliveTest`, or
    /// `AlwaysTest` where it gives `true`, or like the class that it is written in, `ParserTest`.
    fn lambda_name(&self, interface: &str, code: &[Stmt], class: &str) -> String {
        let start = interface.char_indices().rev().find(|(_, c)| c.is_uppercase()).map_or(0, |(i, _)| i);
        let kind = &interface[start..];
        let gives = match code {
            [Stmt { kind: StmtKind::Return(Some(e)) | StmtKind::Expr(e), .. }] => Some(e),
            _ => None,
        };
        let says = gives.and_then(|e| match &e.kind {
            ExprKind::Call { method, .. } => method.split('/').next().map(crate::generate::camel),
            ExprKind::Bool(true) => Some("Always".to_string()),
            ExprKind::Bool(false) => Some("Never".to_string()),
            _ => None,
        });
        let around = self.out.classes.get(class).filter(|_| class != self.out.entry.0);
        let around =
            around.map(|c| c.short.clone()).filter(|n| !n.ends_with(kind) && !n.contains("Anonymous"));
        let names = says.into_iter().chain(around).map(|what| format!("{what}{kind}"));
        let taken = |name: &String| self.out.classes.values().any(|c| c.short == *name);
        names.into_iter().find(|n| !taken(n)).unwrap_or_else(|| format!("{interface}{}", self.lambdas))
    }

    fn returned(&mut self, interface: &str, method: &str, subst: &Subst) -> Type {
        let mut at = vec![interface.to_string()];
        while let Some(c) = at.pop() {
            if let Some(m) = self.method_of(&c, method) {
                let mut s = self.origin[&c].1.clone();
                s.extend(subst.iter().map(|(k, v)| (k.clone(), v.clone())).filter(|(k, _)| k.contains('.')));
                return self.ty(&m.ret, &s);
            }
            at.extend(self.out.supers(&c).map(str::to_string));
        }
        Type::Void
    }

    /// Puts the statics in the order in which they get their first values: a class's own from top
    /// to bottom, each after those of the classes that computing it needs.
    fn order_statics(&mut self) {
        // The classes whose statics a piece of code mentions, and the methods that it calls.
        type Uses = (BTreeSet<String>, BTreeSet<MethodKey>);
        fn uses(p: &Closed, e: &Expr, out: &mut Uses) {
            match &e.kind {
                ExprKind::Static { class, .. } => {
                    out.0.insert(class.clone());
                }
                ExprKind::Call { class, method, direct: true, .. } => {
                    out.0.insert(class.clone());
                    out.1.insert((class.clone(), method.clone()));
                }
                ExprKind::Call { class, method, .. } => {
                    out.1.extend(p.targets(class, method).into_iter().map(|(_, o)| (o, method.clone())));
                }
                ExprKind::New { ctor, .. } => {
                    if let Type::Class(c, _) = &e.ty {
                        out.0.insert(c.clone());
                        out.1.insert((c.clone(), ctor.clone()));
                    }
                }
                _ => {}
            }
        }
        let p = &self.out;
        let mut known: HashMap<MethodKey, Uses> = HashMap::new();
        let mut needs: Vec<BTreeSet<String>> = Vec::new();
        for s in &p.statics {
            let mut found = Uses::default();
            if let Some(e) = &s.init {
                walk_expr(e, &mut |e| uses(p, e, &mut found), &mut |_| {});
            }
            let (mut classes, methods) = found;
            let mut seen: BTreeSet<MethodKey> = methods.clone();
            let mut work: Vec<MethodKey> = methods.into_iter().collect();
            while let Some(k) = work.pop() {
                let (named, called) = known.entry(k.clone()).or_insert_with(|| {
                    let mut found = Uses::default();
                    if let Some(body) = p.methods.get(&k).and_then(|m| m.body.as_ref()) {
                        walk(body, &mut |e| uses(p, e, &mut found), &mut |_| {});
                    }
                    found
                });
                classes.extend(named.iter().cloned());
                work.extend(called.iter().filter(|c| seen.insert((*c).clone())).cloned());
            }
            needs.push(classes);
        }
        let mut of: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (i, s) in p.statics.iter().enumerate() {
            of.entry(&s.class).or_default().push(i);
        }
        for (class, own) in &mut of {
            let fields = &self.source[self.origin[*class].0].fields;
            own.sort_by_key(|i| {
                // One for each kind of a class stands where the source has one for all.
                let name = &p.statics[*i].name;
                let name = name.split('<').next().filter(|n| !n.is_empty()).unwrap_or(name);
                fields.iter().position(|f| f.is_static && f.name == name)
            });
        }
        fn visit<'a>(
            class: &'a str,
            of: &BTreeMap<&'a str, Vec<usize>>,
            needs: &'a [BTreeSet<String>],
            seen: &mut HashSet<&'a str>,
            order: &mut Vec<usize>,
        ) {
            let Some((&class, own)) = of.get_key_value(class) else { return };
            if !seen.insert(class) {
                return;
            }
            for i in own {
                needs[*i].iter().for_each(|c| visit(c, of, needs, seen, order));
                order.push(*i);
            }
        }
        let mut order = Vec::new();
        let mut seen = HashSet::new();
        for s in &p.statics {
            visit(&s.class, &of, &needs, &mut seen, &mut order);
        }
        drop(seen);
        self.out.statics = order.iter().map(|i| p.statics[*i].clone()).collect();
    }

    /// A call of a method that only gives a field, or the keys or values of a map in a field, reads
    /// the field itself.
    fn inline_accessors(&mut self) {
        let mut accessors: HashMap<(String, String), Expr> = HashMap::new();
        let own =
            |e: &Expr| matches!(&e.kind, ExprKind::Field { obj, .. } if matches!(obj.kind, ExprKind::This));
        let part = |e: &Expr| {
            own(e)
                || matches!(&e.kind, ExprKind::Op(op, args)
                    if matches!(op.as_str(), "map.keys" | "map.values") && own(&args[0]))
        };
        let calls: Vec<_> = self.virtual_calls.iter().cloned().collect();
        for (class, method, targs) in calls {
            let method = key(&method, &targs);
            let targets = self.out.targets(&class, &method);
            let mut owners: Vec<&String> = targets.iter().map(|(_, o)| o).collect();
            owners.dedup();
            let [owner] = owners[..] else { continue };
            let Some(m) = self.out.methods.get(&(owner.clone(), method.clone())) else { continue };
            if let Some([Stmt { kind: StmtKind::Return(Some(e)), .. }]) = m.body.as_deref()
                && part(e)
                && m.params.is_empty()
                && self.out.classes[owner].kind != ClassKind::Enum
                && !method.starts_with("toString/")
                && !method.starts_with("hashCode/")
                && !(method == "getMessage/0" && self.out.classes[owner].kind == ClassKind::Exception)
            {
                accessors.insert((class, method), e.clone());
            }
        }
        for m in self.out.methods.values_mut() {
            if let Some(body) = &mut m.body {
                rewrite_stmts(body, &mut |e| {
                    if let ExprKind::Call { class, method, recv: Some(recv), direct: false, .. } = &mut e.kind
                        && let Some(part) = accessors.get(&(class.clone(), method.clone()))
                    {
                        // Whether it has to be there is known by the place.
                        let (id, line) = (e.id, e.line);
                        let recv = std::mem::replace(
                            &mut **recv,
                            Expr { id: 0, ty: Type::Null, line: 0, kind: ExprKind::Null },
                        );
                        *e = Expr { id, ..part.clone() };
                        rewrite(e, &mut |x| {
                            x.line = line;
                            if matches!(x.kind, ExprKind::This) {
                                *x = recv.clone();
                            }
                        });
                    }
                    // What was only known as a collection is a set here.
                    if let ExprKind::Op(op, args) = &mut e.kind
                        && matches!(args.first(), Some(Expr { ty: Type::Set(_), .. }))
                        && op == "list.remove"
                    {
                        *op = "set.remove".into();
                    }
                });
            }
        }
    }
}

/// The locals that `body` declares, lambdas' parameters included.
pub fn declared(body: &[Stmt]) -> Vec<String> {
    let mut out = std::cell::RefCell::new(Vec::new());
    walk(
        body,
        &mut |e| match &e.kind {
            ExprKind::Lambda { params, .. } => out.borrow_mut().extend(params.iter().map(|p| p.name.clone())),
            ExprKind::Match { arms, .. } => {
                for p in arms.iter().flat_map(|a| &a.pats) {
                    pat_names(p, &mut out.borrow_mut());
                }
            }
            _ => {}
        },
        &mut |s| match &s.kind {
            StmtKind::Let { name, .. } | StmtKind::Each { name, .. } => out.borrow_mut().push(name.clone()),
            StmtKind::Try { resources, catches, .. } => {
                out.borrow_mut().extend(resources.iter().map(|r| r.name.clone()));
                out.borrow_mut().extend(catches.iter().map(|c| c.name.clone()));
            }
            _ => {}
        },
    );
    std::mem::take(out.get_mut())
}

pub fn pat_names(p: &Pat, out: &mut Vec<String>) {
    match p {
        Pat::Type { bind: Some(n), .. } => out.push(n.clone()),
        Pat::Record { subs, .. } => subs.iter().for_each(|p| pat_names(p, out)),
        _ => {}
    }
}

/// Whether `body` assigns the local `name`.
pub fn assigns(body: &[Stmt], name: &str) -> bool {
    let mut found = false;
    walk(
        body,
        &mut |e| {
            if let ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } = &e.kind
                && matches!(&target.kind, ExprKind::Local(n) if n == name)
            {
                found = true;
            }
        },
        &mut |_| {},
    );
    found
}

/// What the expression does, whatever its own locals are called and wherever it stands.
pub fn form(e: &Expr) -> String {
    let mut body = vec![Stmt { line: 0, kind: StmtKind::Expr(e.clone()) }];
    let own = declared(&body).into_iter().enumerate();
    rename(&mut body, &own.map(|(i, n)| (n, ExprKind::Local(format!("{i}")))).collect());
    rewrite_stmts(&mut body, &mut |e| (e.id, e.line) = (0, 0));
    fn plain(body: &mut Vec<Stmt>) {
        for s in body {
            s.line = 0;
            own_bodies(s, &mut |b| plain(b));
            inner_bodies(s, &mut |b| plain(b));
        }
    }
    plain(&mut body);
    format!("{body:?}")
}

/// Renames locals, where they are declared and where they are used.
pub fn rename(body: &mut Vec<Stmt>, names: &HashMap<String, ExprKind>) {
    let new = |n: &mut String| {
        if let Some(ExprKind::Local(to)) = names.get(n) {
            *n = to.clone();
        }
    };
    fn pat(p: &mut Pat, new: &dyn Fn(&mut String)) {
        match p {
            Pat::Type { bind: Some(n), .. } => new(n),
            Pat::Record { subs, .. } => subs.iter_mut().for_each(|p| pat(p, new)),
            _ => {}
        }
    }
    fn stmts(body: &mut Vec<Stmt>, new: &dyn Fn(&mut String)) {
        for s in body {
            match &mut s.kind {
                StmtKind::Let { name, .. } => new(name),
                StmtKind::Each { name, body, .. } => {
                    new(name);
                    stmts(body, new);
                }
                StmtKind::If { t, e, .. } => {
                    stmts(t, new);
                    stmts(e, new);
                }
                StmtKind::Loop { update, body, .. } => {
                    stmts(update, new);
                    stmts(body, new);
                }
                StmtKind::Block(b) | StmtKind::Labeled { body: b, .. } => stmts(b, new),
                StmtKind::Try { resources, body, catches, last } => {
                    resources.iter_mut().for_each(|r| new(&mut r.name));
                    stmts(body, new);
                    for c in catches {
                        new(&mut c.name);
                        stmts(&mut c.body, new);
                    }
                    stmts(last, new);
                }
                _ => {}
            }
        }
    }
    stmts(body, &new);
    rewrite_stmts(body, &mut |e| match &mut e.kind {
        ExprKind::Local(n) => {
            if let Some(to) = names.get(n) {
                e.kind = to.clone();
            }
        }
        ExprKind::Lambda { params, body, .. } => {
            params.iter_mut().for_each(|p| new(&mut p.name));
            stmts(body, &new);
        }
        ExprKind::Match { arms, .. } => {
            for a in arms {
                a.pats.iter_mut().for_each(|p| pat(p, &new));
                stmts(&mut a.body, &new);
            }
        }
        _ => {}
    });
}

/// Whether all that the constructor does with the parameter is to keep it in a field.
fn kept_once(body: &[Stmt], name: &str) -> bool {
    let is = |e: &Expr| matches!(&e.kind, ExprKind::Local(n) if n == name);
    let kept = body.iter().any(|s| {
        matches!(&s.kind, StmtKind::Expr(Expr { kind: ExprKind::Assign { target, value }, .. })
            if is(value) && matches!(target.kind, ExprKind::Field { .. }))
    });
    let mut reads = 0;
    walk(body, &mut |e| reads += usize::from(is(e)), &mut |_| {});
    kept && reads == 1
}

/// Whether the order is the one that the values have themselves.
fn natural(by: &Expr) -> bool {
    match &by.kind {
        ExprKind::Null => true,
        ExprKind::Op(name, _) => name == "cmp.natural",
        ExprKind::Cast(e) => natural(e),
        _ => false,
    }
}

/// Whether the expression is what a field holds before anything gives it a value.
fn is_default(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Null | ExprKind::Bool(false) | ExprKind::Int(0) | ExprKind::Char(0) => true,
        ExprKind::Float(n) => n.parse::<f64>().is_ok_and(|n| n.to_bits() == 0),
        _ => false,
    }
}
