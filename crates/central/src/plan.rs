//! The shape each class and container gets in Rust, and the decisions about single places.
//!
//! A decision starts at the leanest form and moves one way only: when writing the code, or rustc
//! checking it, shows that a form cannot hold, the place takes the next one. Every form means the
//! same, so what remains once rustc accepts the program is right, and close to the leanest.
//!
//! For the objects of a class (or of the classes that one variable can hold, a *family*):
//!
//! 1. *Value*: never changed once made, and nobody asks which one it is. A plain struct or enum,
//!    copied where Java copies the reference.
//! 2. *Owned*: changed, but in one place at a time. A plain struct, moved and borrowed.
//! 3. *Pooled*: shared and changed. The objects lie side by side in a `Vec` of the program's
//!    `World`, and a reference is a 4-byte index into it, which is copied freely. This one always
//!    works, since an index borrows nothing.

use crate::failures::Failures;
use crate::generate::together::Start;
use crate::generate::{Wanted, snake};
use crate::infer::{Facts, Shape, Ty};
use crate::ir::*;
use crate::kept::{Kept, Levels};
use crate::specialize::{Closed, MethodKey};
use crate::spread::{Nodes, Places, spread};
use crate::touches::Touches;
use crate::unchanged::changed_later;
use hashbrown::{HashMap, HashSet};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Storage {
    Value,
    Owned,
    Pooled,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// One class: a struct.
    Struct,
    /// Several classes that share nothing and never change: an enum of their fields.
    Enum,
    /// Several classes: one struct with all their fields, and which class it is.
    Flat,
    /// An enum of the program: its constants.
    Constants,
}

#[derive(Clone, Debug)]
pub struct Family {
    pub name: String,
    pub classes: Vec<String>,
    /// Those of them that are made, in the order of the source.
    pub members: Vec<String>,
    pub form: Form,
    pub storage: Storage,
    pub copy: bool,
    /// Its objects never change, and several places hold the same one: each of them has an `Rc`.
    pub shared: bool,
    /// Its objects change after they are made, if only before others have them.
    pub begun: bool,
    /// Where they do, it is while only the method that makes them has them.
    pub young: bool,
    /// What each kind of the objects has is a struct of its own.
    pub parts: bool,
}

/// What a place falls back to.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Repair {
    /// Copy the value here instead of moving or lending it.
    Clone(ExprId),
    /// Give the local a value of its own instead of a loan.
    Own(MethodKey, String),
    /// The loop over a list takes its elements out: the list is not used again.
    Take(MethodKey, String),
    /// Take the field's list out of it for the loop, which does not touch the field.
    Lift(ExprId),
    /// Walk the list by index instead of borrowing it for the loop.
    ByIndex(ExprId),
    /// Write the loop as a loop, not as a chain of iterators.
    Loop(ExprId),
    /// Give the caller a value of its own instead of a loan.
    Return(MethodKey),
    /// Keep a field, by its name in Rust, beside the kind of the family's objects, not in some variants.
    Level(String, String),
    /// Give what each kind of the family's objects has a struct of its own, and look into that where it
    /// is needed, instead of taking the kind apart for all of a method.
    Parts(String),
    Pool(String),
    PoolNode(u32),
    /// Several places have what threads share: each has an `Arc` of it.
    Several(u32),
    /// Reach the objects of pools anew each time in the method, instead of finding them once.
    Reload(MethodKey),
    /// Give the method the place of an object in its pool instead of a loan of it: of the object it
    /// runs on, or of a parameter's.
    Place(MethodKey, Option<usize>),
    /// Lend the value of a local to the name that a test gives it, instead of moving it there.
    Lend(MethodKey, String),
    /// The method looks at its object, and does not take it from its caller.
    Keep(MethodKey),
    /// Read the place each time instead of giving what a test finds there a name.
    Unnamed(MethodKey, String),
    /// Start the local with an empty value: not every way to its first use gives it one.
    Start(MethodKey, String),
    /// Say the type of the local: Rust cannot tell which kind of number it is.
    Typed(MethodKey, String),
    /// Write the operation as a method that wraps around, such as `wrapping_add`: rustc works out
    /// that the operator overflows. The number is that of the right operand; 0 stands for the marks
    /// around every operation, which tell where the one is that rustc speaks of.
    Wrap(ExprId),
    /// The function values of this kind change what they capture: they are `FnMut`.
    Changing(u32),
    /// The objects have a value of their own in the field, by its class and name, instead of a loan.
    Held(String, String),
    /// Nothing to fall back to: the text between two of these marks is what these methods became.
    Here(Vec<MethodKey>),
}

/// The order of a queue: the code that compares `self` with `other`, and what comes along with the
/// elements for it, as code and type.
#[derive(Default, Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct QueueOrder {
    pub code: String,
    pub keys: Vec<(String, String)>,
}

#[derive(Clone, Default, Debug)]
pub struct Decisions {
    pub repairs: HashSet<Repair>,
    pub owned_params: Kept<(MethodKey, String)>,
    pub mutable_params: Kept<(MethodKey, String)>,
    /// The parameters of the function values of a kind that these change.
    pub mutable_given: HashSet<(u32, usize)>,
    pub mutable_self: Kept<MethodKey>,
    pub mutable_locals: Kept<(MethodKey, String)>,
    /// Locals that lend something to change it.
    pub exclusive_locals: Kept<(MethodKey, String)>,
    pub mutable_returns: Kept<MethodKey>,
    /// Names that a test gives the value of a local (`if let Some(x) = x`) and that take it.
    pub moved_names: Kept<(MethodKey, String)>,
    /// Whether a method uses the program's world: 1 to read it, 2 to change it.
    pub world: Levels<MethodKey>,
    /// The methods, and their parameters, that need to know where in its pool an object is.
    pub by_place: Kept<(MethodKey, Option<usize>)>,
    /// The same for the functions kept in values of one kind.
    pub fn_world: Levels<u32>,
    /// Recursive families whose objects are copied somewhere: they hold one another by counted
    /// references, so that a copy takes one object with it and not all that it leads to.
    pub counted: HashSet<String>,
    /// Families of objects that never change, are copied, and hold a lot: an `Rc` is what is copied.
    pub shared: HashSet<String>,
    /// Those that the last text copies in fact, and those that have been owned again since no text did.
    pub copied: HashSet<String>,
    pub alone: HashSet<String>,
    /// Whether objects may be shared like that.
    pub share: bool,
    /// Families whose objects something else holds before they are whole: they need a place.
    pub placed: HashSet<String>,
    /// The statics that are worked out with something that the program changes.
    pub worked_out: HashSet<(String, String)>,
    /// The orders that the queues of each kind are made with, by where they are made.
    pub queues: HashMap<u32, BTreeMap<ExprId, QueueOrder>>,
    /// The order of queues of objects that have none of their own, and whether there are several.
    pub waiting: HashMap<String, (BTreeMap<ExprId, String>, bool)>,
    /// What the failures of each class are made with.
    pub errors: BTreeMap<String, Raised>,
    /// Something tells the failures apart: they are more than a text.
    pub kinds: bool,
    /// The functions that need another name than one of the support library's.
    pub clashing: BTreeSet<String>,
    pub changed: bool,
    /// Who calls what, in the last draft: the world goes along where what is called needs it.
    pub calls: RefCell<HashSet<(User, User)>>,
    pub found: Arc<Mutex<Found>>,
}

/// Something that can take the program's world: a method, or the functions kept in values of one kind.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum User {
    Method(MethodKey),
    Function(u32),
}

/// What has been found out about the program and holds for each draft.
#[derive(Default)]
pub struct Found {
    pub touches: Option<Arc<Touches>>,
    /// The containers that something changes after the start, by their nodes.
    pub changed: Option<Arc<HashSet<u32>>>,
    /// The parameters that lend words of the program.
    pub said: Option<Arc<HashSet<(MethodKey, usize)>>>,
    /// The fields that can hold a loan of what their objects are made with.
    pub borrowed: Option<Arc<BTreeSet<(String, String)>>>,
    /// Which failures there are, given what stands for each method.
    pub failures: Option<(Vec<MethodKey>, Arc<Failures>)>,
    /// What the last generators started with.
    pub start: Option<Arc<Start>>,
    /// What the last text of all of the program has, and the statics that it names.
    pub wanted: Vec<Wanted>,
    pub statics: BTreeSet<(String, String)>,
}

impl std::fmt::Debug for Found {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Found")
    }
}

/// What the failures of a class are made with: a message and a cause, each as whether some have
/// one and whether some have none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Raised {
    pub message: (bool, bool),
    pub cause: (bool, bool),
}

impl Decisions {
    /// Whether something changes the container once more than one place can hold it.
    pub fn changes(&self, f: &Facts, t: Ty) -> bool {
        f.node(t).written && !f.settled.contains(&f.root(t.node))
    }

    /// Whether each place that has the container has to have the same one: a copy would not do.
    pub fn one(&self, f: &Facts, t: Ty) -> bool {
        self.changes(f, t) || f.node(t).written && f.node(t).told_apart
    }

    /// How much has been decided, by kinds of decisions.
    pub fn count(&self) -> String {
        let sets = [
            ("repairs", self.repairs.len()),
            ("owned", self.owned_params.len()),
            ("mut params", self.mutable_params.len() + self.mutable_given.len()),
            ("mut self", self.mutable_self.len()),
            ("mut locals", self.mutable_locals.len()),
            ("exclusive", self.exclusive_locals.len()),
            ("mut returns", self.mutable_returns.len()),
            ("moved", self.moved_names.len()),
            ("world", self.world.values().map(|n| usize::from(*n)).sum()),
            ("places", self.by_place.len()),
            ("fn world", self.fn_world.values().map(|n| usize::from(*n)).sum()),
            ("counted", self.counted.len() + self.shared.len()),
        ];
        sets.map(|(what, n)| format!("{n} {what}")).join(", ")
    }

    /// Which of the decisions that `count` says nothing about are others than those of `old`.
    pub fn others(&self, old: &Decisions) -> Vec<&'static str> {
        let moved = [
            ("placed", self.placed != old.placed),
            ("worked out", self.worked_out != old.worked_out),
            ("queues", self.queues != old.queues),
            ("waiting", self.waiting != old.waiting),
            ("errors", self.errors != old.errors),
            ("kinds", self.kinds != old.kinds),
            ("clashing", self.clashing != old.clashing),
        ];
        moved.into_iter().filter(|(_, moved)| *moved).map(|(what, _)| what).collect()
    }

    pub fn has(&self, r: &Repair) -> bool {
        self.repairs.contains(r)
    }

    /// Whoever calls something that needs the world needs it, too. `known` has the calls of the last
    /// text, where this one is only of some functions.
    pub fn spread_world(&mut self, known: &mut HashSet<(User, User)>) {
        known.extend(self.calls.take());
        let calls = &*known;
        let mut callers: HashMap<&User, Vec<&User>> = HashMap::new();
        for (from, to) in calls {
            callers.entry(to).or_default().push(from);
        }
        let mut open: Vec<User> = callers.keys().map(|u| (*u).clone()).collect();
        while let Some(called) = open.pop() {
            let level = self.level(&called);
            for from in callers.get(&called).into_iter().flatten() {
                if self.level(from) < level {
                    match from {
                        User::Method(k) => self.world.raise(k, level),
                        User::Function(n) => self.fn_world.raise(n, level),
                    };
                    self.changed = true;
                    open.push((*from).clone());
                }
            }
        }
    }

    fn level(&self, user: &User) -> u8 {
        let known = match user {
            User::Method(k) => self.world.get(k),
            User::Function(n) => self.fn_world.get(n),
        };
        known.copied().unwrap_or(0)
    }

    /// What has been found out about the program.
    pub fn known(&self) -> std::sync::MutexGuard<'_, Found> {
        self.found.lock().expect("nothing fails while it holds this")
    }

    /// Takes over what somebody else decided who started from the same decisions.
    pub fn join(&mut self, other: Decisions) {
        // Whatever has been added to these has to be named here.
        let Decisions {
            repairs,
            owned_params,
            mutable_params,
            mutable_given,
            mutable_self,
            mutable_locals,
            exclusive_locals,
            mutable_returns,
            moved_names,
            world,
            by_place,
            fn_world,
            counted,
            shared,
            copied,
            alone,
            share: _,
            placed,
            worked_out,
            queues,
            waiting,
            errors,
            kinds,
            clashing,
            changed,
            calls,
            found: _,
        } = other;
        self.repairs.extend(repairs);
        self.owned_params.join(&owned_params);
        self.mutable_params.join(&mutable_params);
        self.mutable_given.extend(mutable_given);
        self.mutable_self.join(&mutable_self);
        self.mutable_locals.join(&mutable_locals);
        self.exclusive_locals.join(&exclusive_locals);
        self.mutable_returns.join(&mutable_returns);
        self.moved_names.join(&moved_names);
        self.world.join(&world);
        self.by_place.join(&by_place);
        self.fn_world.join(&fn_world);
        self.counted.extend(counted);
        self.shared.extend(shared);
        self.copied.extend(copied);
        self.alone.extend(alone);
        self.placed.extend(placed);
        self.worked_out.extend(worked_out);
        for (kind, orders) in queues {
            self.queues.entry(kind).or_default().extend(orders);
        }
        for (class, (orders, several)) in waiting {
            let known = self.waiting.entry(class).or_default();
            known.0.extend(orders);
            known.1 |= several;
        }
        for (class, raised) in errors {
            let known = self.errors.entry(class).or_default();
            let both = |a: (bool, bool), b: (bool, bool)| (a.0 || b.0, a.1 || b.1);
            known.message = both(known.message, raised.message);
            known.cause = both(known.cause, raised.cause);
        }
        self.kinds |= kinds;
        self.clashing.extend(clashing);
        self.changed |= changed;
        self.calls.get_mut().extend(calls.into_inner());
    }

    pub fn repair(&mut self, r: Repair) {
        self.changed |= self.repairs.insert(r);
    }

    /// The fields of the family that stay beside the kind, by their names in Rust. Where what each kind
    /// has is a struct of its own, code can change it there, and none have to.
    pub fn leveled(&self, family: &str) -> impl Iterator<Item = &str> {
        let parts = self.repairs.contains(&Repair::Parts(family.to_string()));
        self.repairs.iter().filter_map(move |r| match r {
            Repair::Level(of, field) if of == family && !parts => Some(field.as_str()),
            _ => None,
        })
    }
}

pub struct Plan {
    pub families: Vec<Family>,
    pub family_of: HashMap<String, usize>,
    /// Fields that something changes after the object is made.
    pub written_fields: HashSet<(String, String)>,
    /// Those of them that something changes once others can have the object.
    late_fields: HashSet<(String, String)>,
    /// Fields whose value holds, by value, an object of the class itself.
    pub boxed: HashSet<(String, String)>,
    /// The families whose objects some object of their own holds by value.
    pub recursive: HashSet<usize>,
    /// Fields of a flat family that some of its classes do not have and that have no empty value.
    pub optional: HashSet<(String, String)>,
    /// Fields that only some classes of a flat family have, which the variants of its kind hold.
    pub varied: HashSet<(String, String)>,
    /// What each method does, with all that it calls.
    pub does: HashMap<MethodKey, Does>,
    /// The fields that code assigns which runs where no call names it: functions kept as values,
    /// and the methods that printing and comparing an object run.
    pub unseen_assigns: Places,
    /// The containers that it makes longer or shorter.
    pub unseen_resizes: Nodes,
    /// The families and those of their methods that some call finds by the object's class.
    pub dispatched: HashSet<(usize, String)>,
    pub touches: Arc<Touches>,
    /// The containers that something changes after the start, by their nodes.
    pub changed: Arc<HashSet<u32>>,
    /// The parameters that lend words of the program, by their places.
    pub said: Arc<HashSet<(MethodKey, usize)>>,
    /// The fields that hold a loan of what their objects are made with.
    pub borrowed: BTreeSet<(String, String)>,
    /// The families whose objects have such a field, or hold one that has: their types say `<'a>`.
    pub looking: BTreeSet<usize>,
}

/// The classes of every variable, method and field that the program really uses, and those with code
/// for their objects.
pub fn used_types(p: &Closed) -> HashSet<String> {
    let own = p.methods.iter().filter(|(_, m)| m.kind != MethodKind::Static && m.body.is_some());
    own.map(|(k, _)| k.0.clone()).chain(held_types(p)).collect()
}

/// The classes of every variable, method and field that the program really uses.
pub fn held_types(p: &Closed) -> HashSet<String> {
    fn add(t: &Type, out: &mut HashSet<String>) {
        if let Type::Class(n, _) = t {
            out.insert(n.clone());
        }
        t.map(&mut |t| {
            add(t, out);
            t.clone()
        });
    }
    let mut out = HashSet::new();
    let mut found = Vec::new();
    for m in p.methods.values() {
        // What a constructor makes is known by where it is called.
        found.extend((m.kind != MethodKind::Ctor).then_some(&m.ret));
        found.extend(m.params.iter().map(|p| &p.ty));
        let mut more = Vec::new();
        walk(
            m.body.as_deref().unwrap_or_default(),
            &mut |e| {
                if !matches!(e.kind, ExprKind::This) {
                    found.push(&e.ty);
                }
            },
            &mut |s| {
                if let StmtKind::Let { ty, .. } | StmtKind::Each { ty, .. } = &s.kind {
                    more.push(ty);
                }
            },
        );
        found.extend(more);
    }
    for c in &p.created {
        found.extend(p.classes[c].fields.iter().map(|f| &f.ty));
    }
    for s in &p.statics {
        found.push(&s.ty);
        if let Some(init) = &s.init {
            walk_expr(init, &mut |e| found.push(&e.ty), &mut |_| {});
        }
    }
    for t in found {
        add(t, &mut out);
    }
    out
}

/// How many variants hold a field each on their own, at the most.
const FEW: usize = 3;

impl Plan {
    pub fn new(p: &Closed, f: &Facts, d: &Decisions) -> Plan {
        let used = used_types(p);
        let names: Vec<&String> = p.classes.keys().collect();
        let mut group: HashMap<&str, &str> = names.iter().map(|n| (n.as_str(), n.as_str())).collect();
        fn find<'a>(g: &HashMap<&'a str, &'a str>, mut n: &'a str) -> &'a str {
            while g[n] != n {
                n = g[n];
            }
            n
        }
        for (n, c) in &p.classes {
            for s in p.supers(n) {
                let Some((s, sup)) = p.classes.get_key_value(s) else { continue };
                let linked = c.kind == ClassKind::Exception
                    || sup.kind != ClassKind::Interface
                    || p.all_supers(s).iter().any(|above| used.contains(*above));
                if linked {
                    let (a, b) = (find(&group, n), find(&group, s));
                    group.insert(a, b);
                }
            }
        }
        let mut groups: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for n in &names {
            groups.entry(find(&group, n)).or_default().push(n.to_string());
        }
        let (touches, changed, said, borrowed) = {
            let mut known = d.known();
            let touches = known.touches.get_or_insert_with(|| Arc::new(Touches::find(p))).clone();
            let changed = known.changed.get_or_insert_with(|| Arc::new(changed_later(p, f))).clone();
            let said = known.said.get_or_insert_with(|| Arc::new(crate::said::said(p))).clone();
            let borrowed = known.borrowed.get_or_insert_with(|| Arc::new(crate::borrowed::find(p, f)));
            (touches, changed, said, borrowed.clone())
        };
        let mut plan = Plan {
            families: Vec::new(),
            family_of: HashMap::new(),
            written_fields: HashSet::new(),
            late_fields: HashSet::new(),
            boxed: HashSet::new(),
            recursive: HashSet::new(),
            optional: HashSet::new(),
            varied: HashSet::new(),
            does: HashMap::new(),
            unseen_assigns: Places::default(),
            unseen_resizes: Nodes::default(),
            dispatched: HashSet::new(),
            touches,
            changed,
            said,
            borrowed: BTreeSet::new(),
            looking: BTreeSet::new(),
        };
        plan.effects(p, f);
        for classes in groups.into_values() {
            let mut members: Vec<String> =
                classes.iter().filter(|c| p.created.contains(*c)).cloned().collect();
            members.sort_by_key(|m| p.classes[m].order());
            let kind = p.classes[&classes[0]].kind;
            // The class that all of them extend; an interface only where no class is.
            let root = classes
                .iter()
                .max_by_key(|c| {
                    let below = members.iter().filter(|m| p.extends(m, c)).count();
                    (
                        below,
                        p.classes[*c].kind != ClassKind::Interface,
                        std::cmp::Reverse(p.classes[*c].order()),
                    )
                })
                .expect("a family has a class");
            let is_enum =
                classes.iter().any(|c| p.classes[c].kind == ClassKind::Enum) && kind != ClassKind::Exception;
            let shared = classes.iter().any(|c| {
                !p.classes[c].fields.is_empty() && members.iter().filter(|m| p.extends(m, c)).count() > 1
            });
            let written = classes.iter().any(|c| plan.written_fields.iter().any(|(w, _)| w == c));
            let named = if members.len() == 1 { &members[0] } else { root };
            // What only some of the objects have goes into the variants for them.
            let all_have =
                |c: &String| !p.classes[c].fields.is_empty() && members.iter().all(|m| p.extends(m, c));
            let leveled = d.leveled(named).next().is_some();
            let alike = classes.iter().any(all_have) || leveled;
            // What several kinds have is beside the kind then, for each of them to find.
            let parts = d.has(&Repair::Parts(named.clone()));
            let form = if is_enum
                && members.iter().all(|m| p.classes[m].kind == ClassKind::Enum || enum_body(p, m))
            {
                Form::Constants
            } else if members.len() < 2 {
                Form::Struct
            } else if (written || leveled || shared && !apart(p, f, &classes, &members))
                && (alike || parts && shared || kind == ClassKind::Exception)
                || alike && members.len() >= crate::common::KINDS
            {
                Form::Flat
            } else {
                Form::Enum
            };
            let index = plan.families.len();
            for c in &classes {
                plan.family_of.insert(c.clone(), index);
            }
            let begun = written || classes.iter().any(|c| f.begun.contains(c));
            let young = !begun || classes.iter().all(|c| f.young.whole(p, c));
            plan.families.push(Family {
                name: named.clone(),
                classes,
                members,
                form,
                storage: Storage::Value,
                copy: form == Form::Constants,
                shared: false,
                begun,
                young,
                parts,
            });
        }
        plan.borrowed = borrowed.iter().filter(|x| plan.can_look(p, d, x)).cloned().collect();
        // What one of them leads to can have a place in a pool, or be copied as it is, after all, and
        // so can an object that holds one that looks at something.
        loop {
            plan.storage(p, f, d);
            plan.find_looking(p, f);
            let kept = plan.kept_for_long(p, f);
            let held = |x: &(String, String)| {
                let t = f.fields[x];
                let looks =
                    matches!(f.shape(t), Shape::Class(c) if plan.looking.contains(&plan.family_of[c]));
                looks || plan.is_copy(f, d, t) || kept.contains(&plan.family_of[&x.0])
            };
            let held: Vec<_> = plan.borrowed.iter().filter(|x| held(x)).cloned().collect();
            if held.is_empty() {
                break;
            }
            held.iter().for_each(|x| _ = plan.borrowed.remove(x));
        }
        plan.boxes(p, f);
        plan.varied(p, d);
        plan.optional(p, f);
        plan.find_dispatched(p);
        plan
    }

    /// Whether the field can hold a loan, as far as the shape of its class goes and what has been
    /// decided says.
    fn can_look(&self, p: &Closed, d: &Decisions, (class, field): &(String, String)) -> bool {
        let family = self.family(class);
        family.form == Form::Struct
            && family.classes.len() == 1
            && !d.has(&Repair::Held(class.clone(), field.clone()))
            && !d.has(&Repair::Pool(class.clone()))
            && !p.classes[class].fields.is_empty()
    }

    /// Finds the families whose objects have a loan somewhere in them.
    fn find_looking(&mut self, p: &Closed, f: &Facts) {
        self.looking = self.borrowed.iter().map(|(c, _)| self.family_of[c]).collect();
        loop {
            let holds = |family: &Family| {
                let mut fields =
                    family.classes.iter().flat_map(|c| p.classes[c].fields.iter().map(move |x| (c, x)));
                fields.any(|(c, x)| {
                    !x.is_static
                        && matches!(f.shape(f.fields[&(c.clone(), x.name.clone())]), Shape::Class(of)
                            if self.looking.contains(&self.family_of[of]))
                })
            };
            let more: Vec<usize> = (0..self.families.len())
                .filter(|i| !self.looking.contains(i) && holds(&self.families[*i]))
                .collect();
            if self.looking.is_empty() || more.is_empty() {
                return;
            }
            self.looking.extend(more);
        }
    }

    /// The families whose objects are in a pool, or in an object that is, though they look at something.
    fn kept_for_long(&self, p: &Closed, f: &Facts) -> BTreeSet<usize> {
        let mut out: BTreeSet<usize> = BTreeSet::new();
        let pooled = |i: &usize| self.families[*i].storage == Storage::Pooled || self.families[*i].shared;
        let mut open: Vec<usize> = self.looking.iter().copied().filter(pooled).collect();
        while let Some(i) = open.pop() {
            if !out.insert(i) {
                continue;
            }
            for c in &self.families[i].classes {
                for x in &p.classes[c].fields {
                    if let Shape::Class(of) = f.shape(f.fields[&(c.clone(), x.name.clone())]) {
                        open.push(self.family_of[of]);
                    }
                }
            }
        }
        out
    }

    /// Whether the objects of the class's family have a loan somewhere in them.
    pub fn holds_loan(&self, class: &str) -> bool {
        self.family_of.get(class).is_some_and(|i| self.looking.contains(i))
    }

    /// Whether the field holds a loan.
    pub fn lends(&self, class: &str, field: &str) -> bool {
        !self.borrowed.is_empty() && self.borrowed.contains(&(class.to_string(), field.to_string()))
    }

    /// Whether objects of the class's family hold others of it by value.
    pub fn recursive(&self, class: &str) -> bool {
        self.recursive.contains(&self.family_of[class])
    }

    pub fn family(&self, class: &str) -> &Family {
        &self.families[self.family_of[class]]
    }

    /// Whether two objects of the family never have the same address: those without any contents
    /// may, wherever they are.
    fn has_size(&self, p: &Closed, f: &Facts, family: &Family) -> bool {
        family.form != Form::Struct
            || family.classes.iter().any(|c| {
                let shape = |x: &Field| f.shape(f.fields[&(c.clone(), x.name.clone())]).clone();
                p.classes[c].fields.iter().any(|x| !matches!(shape(x), Shape::Class(_) | Shape::Unknown))
            })
    }

    fn storage(&mut self, p: &Closed, f: &Facts, d: &Decisions) {
        // Assume the best of every family and take back what does not hold until nothing changes.
        for i in 0..self.families.len() {
            let family = &self.families[i];
            if family.form == Form::Constants {
                continue;
            }
            let exception = p.classes[&family.classes[0]].kind == ClassKind::Exception;
            let written = family.classes.iter().any(|c| self.late_fields.iter().any(|(w, _)| w == c));
            let identity = family.classes.iter().any(|c| f.identity.contains(c));
            let asked = family.classes.iter().any(|c| d.has(&Repair::Pool(c.clone())));
            let shared = asked && !exception && !written && family.young && !d.placed.contains(&family.name);
            let storage = if shared {
                Storage::Value
            } else if asked {
                Storage::Pooled
            } else if exception || !written && !identity {
                Storage::Value
            } else if identity && !self.has_size(p, f, family) {
                Storage::Pooled
            } else {
                // Objects that are told apart by where they are must not be copied either.
                Storage::Owned
            };
            self.families[i].storage = storage;
            self.families[i].shared = shared;
            self.families[i].copy = false;
        }
        loop {
            let mut changed = false;
            for i in 0..self.families.len() {
                let family = &self.families[i];
                if family.storage != Storage::Value || family.form == Form::Constants {
                    continue;
                }
                let value = family.classes.iter().all(|c| {
                    p.classes[c].fields.iter().all(|x| {
                        let t = f.fields[&(c.clone(), x.name.clone())];
                        // Nothing copies the number where nothing copies the object.
                        self.lends(c, &x.name)
                            || self.is_value(f, d, t, 0)
                            || family.shared && f.takes_turns(t)
                    })
                });
                if !value && p.classes[&family.classes[0]].kind != ClassKind::Exception {
                    let family = &mut self.families[i];
                    let shared = std::mem::take(&mut family.shared);
                    family.storage = if shared { Storage::Pooled } else { Storage::Owned };
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        loop {
            let mut changed = false;
            for i in 0..self.families.len() {
                let family = &self.families[i];
                if family.copy
                    || family.shared
                    || family.begun
                    || family.storage != Storage::Value
                    || family.members.is_empty()
                {
                    continue;
                }
                let fields: Vec<(&String, &String)> = family
                    .classes
                    .iter()
                    .flat_map(|c| p.classes[c].fields.iter().map(move |x| (c, &x.name)))
                    .collect();
                let copied = |(c, x): &(&String, &String)| {
                    self.lends(c, x) || self.is_copy(f, d, f.fields[&(c.to_string(), x.to_string())])
                };
                let exception = p.classes[&family.classes[0]].kind == ClassKind::Exception;
                if !exception && fields.len() <= 6 && fields.iter().all(copied) {
                    self.families[i].copy = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }

    /// Whether a copy of the value cannot be told from the value.
    pub fn is_value(&self, f: &Facts, d: &Decisions, t: Ty, depth: u32) -> bool {
        let n = f.node(t);
        match &n.shape {
            Shape::Class(c) => {
                let family = self.family(c);
                family.form == Form::Constants || family.storage != Storage::Owned
            }
            Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Map => {
                d.has(&Repair::PoolNode(f.root(t.node)))
                    || !d.one(f, t)
                        && (depth > 8 || n.args.iter().all(|a| self.is_value(f, d, *a, depth + 1)))
            }
            Shape::Entry | Shape::Opt => {
                depth > 8 || n.args.iter().all(|a| self.is_value(f, d, *a, depth + 1))
            }
            Shape::Builder | Shape::Random | Shape::Input | Shape::Lines => {
                d.has(&Repair::PoolNode(f.root(t.node)))
            }
            Shape::Iter | Shape::Stream => false,
            Shape::Lib(_) | Shape::Guarded => !f.takes_turns(t) || d.has(&Repair::Several(f.root(t.node))),
            _ => true,
        }
    }

    pub fn is_copy(&self, f: &Facts, d: &Decisions, t: Ty) -> bool {
        let n = f.node(t);
        match &n.shape {
            Shape::Prim(_) | Shape::Void | Shape::Unknown => true,
            Shape::Str => !f.dynamic(t),
            Shape::Fn => f.is_pointer(t),
            Shape::Class(c) => {
                let family = self.family(c);
                family.copy || family.storage == Storage::Pooled
            }
            Shape::Opt | Shape::Entry => n.args.iter().all(|a| self.is_copy(f, d, *a)),
            // One that nothing writes to: a second one is as good as the first.
            Shape::Array if !n.written && f.length(t).is_some_and(|n| n <= crate::layout::FEW) => {
                matches!(f.shape(n.args[0]), Shape::Prim(_)) && !f.null(n.args[0])
            }
            Shape::Array
            | Shape::List
            | Shape::Deque
            | Shape::Set
            | Shape::Map
            | Shape::Builder
            | Shape::Random
            | Shape::Input
            | Shape::Lines => d.has(&Repair::PoolNode(f.root(t.node))),
            _ => false,
        }
    }

    /// Finds the fields that go into the kinds of flat families: those that only a few classes have. What
    /// most of them have stays beside the kind, though some do without it, and so is written once.
    fn varied(&mut self, p: &Closed, d: &Decisions) {
        let kinds = |x: &&Family| x.form == Form::Flat && p.classes[&x.name].kind != ClassKind::Exception;
        for family in self.families.iter().filter(kinds) {
            let mut have: HashMap<&str, HashSet<&str>> = HashMap::new();
            for c in &family.classes {
                for x in &p.classes[c].fields {
                    let below = family.members.iter().filter(|m| p.extends(m, c));
                    have.entry(&x.name).or_default().extend(below.map(String::as_str));
                }
            }
            for c in &family.classes {
                let below = family.members.iter().filter(|m| p.extends(m, c)).count();
                let few = |x: &&Field| {
                    let level = || d.leveled(&family.name).any(|f| f == snake(&x.name));
                    // With structs of their own, two kinds can have fields of one name, each its own.
                    let n = if family.parts { below } else { have[x.name.as_str()].len() };
                    n <= if family.parts { 1 } else { FEW } && 2 * n <= family.members.len() && !level()
                };
                self.varied
                    .extend(p.classes[c].fields.iter().filter(few).map(|x| (c.clone(), x.name.clone())));
            }
        }
    }

    /// The fields that the variant of the class holds, each with the class that declares it.
    pub fn held(&self, p: &Closed, class: &str) -> Vec<(String, String)> {
        crate::generate::lineage(p, class)
            .into_iter()
            .flat_map(|c| {
                p.classes[&c].fields.iter().map(move |x| (c.clone(), x.name.clone())).collect::<Vec<_>>()
            })
            .filter(|x| self.varied.contains(x) || self.families[self.family_of[class]].form == Form::Enum)
            .collect()
    }

    /// Finds the fields of flat families that some objects lack and that have no empty value.
    fn optional(&mut self, p: &Closed, f: &Facts) {
        for family in self.families.iter().filter(|x| x.form == Form::Flat) {
            for c in family.classes.iter().filter(|c| !family.members.iter().all(|m| p.extends(m, c))) {
                for x in &p.classes[c].fields {
                    if self.varied.contains(&(c.clone(), x.name.clone())) {
                        continue;
                    }
                    let empty = match f.shape(f.fields[&(c.clone(), x.name.clone())]) {
                        Shape::Class(k) => {
                            let of = self.family(k);
                            of.form == Form::Constants || of.storage == Storage::Pooled
                        }
                        Shape::Fn
                        | Shape::Random
                        | Shape::Input
                        | Shape::Lines
                        | Shape::Iter
                        | Shape::Entry => false,
                        _ => true,
                    };
                    if !empty {
                        self.optional.insert((c.clone(), x.name.clone()));
                    }
                }
            }
        }
    }

    /// Finds the fields that hold their own family by value, which need a box.
    fn boxes(&mut self, p: &Closed, f: &Facts) {
        let mut holds: HashMap<usize, BTreeSet<usize>> = HashMap::new();
        let mut direct = Vec::new();
        for (i, family) in self.families.iter().enumerate() {
            if family.storage == Storage::Pooled || family.form == Form::Constants {
                continue;
            }
            for c in &family.classes {
                for x in p.classes[c].fields.iter().filter(|x| !self.lends(c, &x.name)) {
                    if let Shape::Class(k) = f.shape(f.fields[&(c.clone(), x.name.clone())]) {
                        let j = self.family_of[k];
                        let to = &self.families[j];
                        if to.storage != Storage::Pooled && !to.shared && to.form != Form::Constants {
                            holds.entry(i).or_default().insert(j);
                            direct.push((c.clone(), x.name.clone(), i, j));
                        }
                    }
                }
            }
        }
        let reaches = |from: usize, to: usize| {
            let mut seen = BTreeSet::new();
            let mut work = vec![from];
            while let Some(n) = work.pop() {
                if n == to {
                    return true;
                }
                if seen.insert(n) {
                    work.extend(holds.get(&n).into_iter().flatten());
                }
            }
            false
        };
        for (c, n, i, j) in &direct {
            if reaches(*j, *i) {
                self.boxed.insert((c.clone(), n.clone()));
                self.recursive.insert(*j);
            }
        }
    }

    /// What each method assigns and resizes, itself and through what it calls.
    fn effects(&mut self, p: &Closed, f: &Facts) {
        let mut calls: HashMap<MethodKey, HashSet<MethodKey>> = HashMap::new();
        let parts = crate::touches::for_subclasses(p);
        for (k, m) in &p.methods {
            let Some(body) = &m.body else { continue };
            // What a constructor gives its own object, nobody has seen before.
            let makes = m.kind == MethodKind::Ctor && !parts.contains(k);
            let mut called = HashSet::new();
            let mut does = Does::default();
            let mut targets = HashSet::new();
            let mut eachs = Vec::new();
            let skip: HashSet<ExprId> = if m.kind == MethodKind::Ctor {
                let plan = crate::construct::plan(body);
                let rest = plan.rest.as_ptr();
                let mut first = HashSet::new();
                for s in body.iter().take_while(|s| !std::ptr::eq(*s, rest)) {
                    walk_stmt(
                        s,
                        &mut |e| {
                            first.insert(e.id);
                        },
                        &mut |_| {},
                    );
                }
                first
            } else {
                HashSet::new()
            };
            walk(
                body,
                &mut |e| match &e.kind {
                    ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } => {
                        if !targets.contains(&e.id) {
                            does.reads.insert((class.clone(), name.clone()));
                        }
                    }
                    ExprKind::Index { array, .. } => {
                        does.looks.extend(f.exprs[array.id as usize].map(|t| f.root(t.node)));
                    }
                    ExprKind::Concat(args) if opaque(p, f, "concat", args) => {
                        does.opaque = true;
                    }
                    ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                        if matches!(e.kind, ExprKind::Assign { .. }) {
                            targets.insert(target.id);
                        }
                        does.resizes.extend(exchanged(f, e));
                        if let ExprKind::Field { obj, class, name } = &target.kind {
                            if !(makes && matches!(obj.kind, ExprKind::This)) {
                                does.assigns.insert((class.clone(), name.clone()));
                            }
                            if (!matches!(obj.kind, ExprKind::This) || !skip.contains(&e.id))
                                && !f.young.writes.contains(&e.id)
                            {
                                self.written_fields.insert((class.clone(), name.clone()));
                                if !f.given_first.contains(&target.id) {
                                    self.late_fields.insert((class.clone(), name.clone()));
                                }
                            }
                        }
                        if let ExprKind::Static { class, name } = &target.kind {
                            does.assigns.insert((class.clone(), name.clone()));
                        }
                    }
                    ExprKind::Op(name, args) => {
                        does.resizes.extend(exchanged(f, e));
                        if resizes(name)
                            && let Some(t) = args.first().and_then(|a| f.exprs[a.id as usize])
                        {
                            does.resizes.insert(f.root(t.node));
                        }
                        does.looks.extend(
                            args.iter().filter_map(|a| f.exprs[a.id as usize]).map(|t| f.root(t.node)),
                        );
                        if opaque(p, f, name, args) {
                            does.opaque = true;
                        }
                    }
                    ExprKind::Call { class, method, direct, .. } => {
                        if *direct {
                            called.insert((class.clone(), method.clone()));
                        } else {
                            called.extend(
                                p.targets(class, method).into_iter().map(|(_, o)| (o, method.clone())),
                            );
                        }
                    }
                    ExprKind::New { ctor, .. } => {
                        if let Type::Class(c, _) = &e.ty {
                            called.insert((c.clone(), ctor.clone()));
                        }
                    }
                    _ => {}
                },
                &mut |s| {
                    if let StmtKind::Each { over, .. } = &s.kind {
                        eachs.push(over.id);
                    }
                },
            );
            does.looks
                .extend(eachs.into_iter().filter_map(|id| f.exprs[id as usize]).map(|t| f.root(t.node)));
            self.does.insert(k.clone(), does);
            calls.insert(k.clone(), called);
        }
        spread(&mut self.does, &calls, Does::join);
        let mut unseen = Places::default();
        let mut resized = Nodes::default();
        for (k, m) in &p.methods {
            if matches!(
                k.1.split('/').next(),
                Some("toString" | "equals" | "hashCode" | "compareTo" | "compare")
            ) {
                self.does.get(k).into_iter().for_each(|d| {
                    unseen.join(&d.assigns);
                    resized.join(&d.resizes);
                });
            }
            let mut functions = Vec::new();
            walk(
                m.body.as_deref().unwrap_or_default(),
                &mut |e| {
                    if let ExprKind::Lambda { body, .. } = &e.kind {
                        functions.push(body);
                    }
                },
                &mut |_| {},
            );
            for body in functions {
                walk(
                    body,
                    &mut |e| {
                        unseen.join(&self.assigned_by(p, e));
                        resized.extend(exchanged(f, e));
                        if let ExprKind::Op(name, args) = &e.kind
                            && resizes(name)
                        {
                            resized.extend(
                                args.first().and_then(|a| f.exprs[a.id as usize]).map(|t| f.root(t.node)),
                            );
                        }
                    },
                    &mut |_| {},
                );
                let called = crate::touches::calls(p, body);
                called.iter().filter_map(|k| self.does.get(k)).for_each(|d| _ = resized.join(&d.resizes));
            }
        }
        self.unseen_assigns = unseen;
        self.unseen_resizes = resized;
    }

    /// Finds the methods that some call finds by the class of its object.
    fn find_dispatched(&mut self, p: &Closed) {
        let mut found = HashSet::new();
        let mut see = |e: &Expr| {
            if let ExprKind::Call { class, method, direct: false, .. } = &e.kind {
                let mut owners: Vec<String> = p.targets(class, method).into_iter().map(|(_, o)| o).collect();
                owners.sort();
                owners.dedup();
                if owners.len() > 1 {
                    found.insert((self.family_of[class], method.clone()));
                }
            }
        };
        for m in p.methods.values() {
            walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
        }
        self.dispatched = found;
    }

    /// Whether a call of the method, which goes to one class only, is one for any object of the
    /// family: there is a function that does it for all of them.
    pub fn for_all(&self, class: &str, method: &str) -> bool {
        self.family_of.get(class).is_some_and(|f| self.dispatched.contains(&(*f, method.to_string())))
    }

    /// The fields that `e` alone, without what is in it, assigns, itself or through what it calls.
    pub fn assigned_by(&self, p: &Closed, e: &Expr) -> Places {
        let mut out = Places::default();
        let mut add = |k: MethodKey| {
            if let Some(does) = self.does.get(&k) {
                out.join(&does.assigns);
                if does.opaque {
                    out.join(&self.unseen_assigns);
                }
            }
        };
        match &e.kind {
            ExprKind::Assign { target, .. } | ExprKind::Update { target, .. } => {
                if let ExprKind::Field { class, name, .. } | ExprKind::Static { class, name } = &target.kind {
                    out.insert((class.clone(), name.clone()));
                }
            }
            ExprKind::Call { class, method, direct: true, .. } => add((class.clone(), method.clone())),
            ExprKind::Call { class, method, .. } => {
                p.targets(class, method).into_iter().for_each(|(_, o)| add((o, method.clone())));
            }
            ExprKind::New { ctor, .. } => {
                if let Type::Class(c, _) = &e.ty {
                    add((c.clone(), ctor.clone()));
                }
            }
            _ => {}
        }
        out
    }

    /// Whether the method, or what it calls, assigns the field.
    pub fn assigns(&self, method: &MethodKey, field: &(String, String)) -> bool {
        self.does.get(method).is_some_and(|d| d.assigns.contains(field))
    }

    /// Whether the method, or what it calls, changes how much is in the container.
    pub fn resizes(&self, method: &MethodKey, container: u32) -> bool {
        self.does.get(method).is_some_and(|d| {
            d.resizes.contains(&container) || d.opaque && self.unseen_resizes.contains(&container)
        })
    }

    /// Whether the method, or what it calls, looks at what is in the container.
    pub fn looks(&self, method: &MethodKey, container: u32) -> bool {
        self.does.get(method).is_some_and(|d| d.looks.contains(&container))
    }
}

/// What a method does, with all that it calls.
#[derive(Clone, Default)]
pub struct Does {
    /// The fields that it assigns.
    pub assigns: Places,
    /// Those that it reads.
    pub reads: Places,
    /// The containers that it makes longer or shorter.
    resizes: Nodes,
    /// Those whose elements it looks at.
    looks: Nodes,
    /// It runs code which no call names: a function value, an object's text.
    pub opaque: bool,
}

impl Does {
    fn join(&mut self, other: &Does) -> bool {
        let louder = other.opaque && !self.opaque;
        self.opaque |= other.opaque;
        let mut new = self.assigns.join(&other.assigns);
        new |= self.reads.join(&other.reads);
        new |= self.resizes.join(&other.resizes);
        self.looks.join(&other.looks) || new || louder
    }
}

/// Whether the objects of a family differ too much to share one struct: one of them holds other
/// objects of the family that the rest do not have.
fn apart(p: &Closed, f: &Facts, classes: &[String], members: &[String]) -> bool {
    classes.iter().any(|c| {
        !members.iter().all(|m| p.extends(m, c))
            && p.classes[c].fields.iter().any(|x| match f.shape(f.fields[&(c.clone(), x.name.clone())]) {
                Shape::Class(k) => classes.contains(k),
                _ => false,
            })
    })
}

/// Whether the class is the body of an enum's constant.
pub fn enum_body(p: &Closed, class: &str) -> bool {
    p.classes.values().any(|c| c.constants.iter().any(|k| k.class.as_deref() == Some(class)))
}

/// Whether an operation can run code of the program that no call names: a function it is given, or
/// an object's `toString`, `equals`, `hashCode` or `compareTo`.
pub fn opaque(p: &Closed, f: &Facts, op: &str, args: &[Expr]) -> bool {
    fn runs(p: &Closed, f: &Facts, t: Ty, depth: u32) -> bool {
        match f.shape(t) {
            Shape::Fn | Shape::Unknown => true,
            Shape::Class(c) => p.classes[c].kind != ClassKind::Enum,
            _ => depth > 4 || f.node(t).args.iter().any(|a| runs(p, f, *a, depth + 1)),
        }
    }
    let plain = op.starts_with("list.get")
        || op.starts_with("list.set")
        || op.starts_with("list.new")
        || op.starts_with("list.push")
        || matches!(op, "array.push" | "array.empty")
        || op.starts_with("list.remove_")
        || op.starts_with("deque.p")
        || op.starts_with("opt.")
        || matches!(op, "len" | "array.len" | "is_empty" | "is_null" | "non_null_test" | "same_value");
    !plain && args.iter().any(|a| f.exprs[a.id as usize].is_none_or(|t| runs(p, f, t, 0)))
}

/// The kind of container of which `e` puts another one in the place of an element.
pub fn exchanged(f: &Facts, e: &Expr) -> Option<u32> {
    let to = match &e.kind {
        ExprKind::Assign { target, .. } if matches!(target.kind, ExprKind::Index { .. }) => target,
        ExprKind::Op(name, args) if name == "list.set" => &args[2],
        _ => return None,
    };
    let t = f.exprs[to.id as usize]?;
    matches!(f.shape(t), Shape::Array | Shape::List | Shape::Deque | Shape::Set | Shape::Map)
        .then(|| f.root(t.node))
}

/// Whether an operation can change how many elements its first operand has.
pub fn resizes(op: &str) -> bool {
    matches!(
        op,
        "clear"
            | "add_all"
            | "map.put_all"
            | "remove_all"
            | "retain_all"
            | "remove_if"
            | "map.remove_if"
            | "list.push"
            | "array.push"
            | "list.push_first"
            | "list.push_all"
            | "deque.push_front"
            | "deque.push_back"
            | "deque.offer"
            | "deque.offer_front"
            | "list.push_value"
            | "set.add"
            | "list.insert"
            | "list.insert_all"
            | "list.remove_at"
            | "list.swap_remove"
            | "list.remove"
            | "list.remove_first"
            | "list.remove_last"
            | "deque.pop_front"
            | "deque.pop_back"
            | "deque.poll_front"
            | "deque.poll_back"
            | "deque.remove"
            | "set.remove"
            | "set.poll_first"
            | "set.poll_last"
            | "map.put"
            | "map.put_if_absent"
            | "map.remove"
            | "map.compute"
            | "map.compute_if_absent"
            | "map.compute_if_present"
            | "map.merge"
            | "map.poll_first"
            | "map.poll_last"
            | "sb.push"
            | "sb.insert"
            | "sb.set_len"
            | "sb.delete"
            | "sb.delete_at"
            | "sb.replace"
            | "sb.push_range"
            | crate::lent_texts::BACK
            | "iter.remove"
    )
}
