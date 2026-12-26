//! Writes functions for what that decides about the program, on all the machine's cores. Each core
//! starts from the same decisions, and what all of them add is put together: decisions are only ever
//! added, so that it does not matter who came to one first. The text itself is of no use.

use super::known::Known;
use super::scopes::Reached;
use super::{Gen, Names, Wanted, exceptions, group_of, snake};
use crate::failures::Failures;
use crate::infer::{Facts, Ty};
use crate::ir::{Expr, ExprKind, Type, walk};
use crate::left;
use crate::plan::{Decisions, Family, Plan, Repair};
use crate::specialize::{Closed, MethodKey};
use crate::spread;
use hashbrown::{HashMap, HashSet};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};

/// The parts that the functions are written in, however many cores there are: what is decided must
/// not depend on them.
const PARTS: usize = 24;

/// What all generators with the same storage start with.
pub struct Start {
    /// The decisions that it was made from.
    from: (HashSet<Repair>, HashSet<String>),
    pub plan: Arc<Plan>,
    pub failures: Arc<Failures>,
    pub known: Arc<Known>,
    pub told: BTreeSet<String>,
    pub buffered: bool,
    pub common: Arc<Common>,
    pub names: Named,
    /// What the containers in pools are called.
    words: HashMap<String, String>,
}

/// What the functions look up again and again.
pub struct Common {
    /// What the program's statics are called in Rust.
    pub statics: HashSet<String>,
    /// The types of the fields that the classes of each family have, by its number.
    pub fields: Vec<Vec<Ty>>,
    /// What can be reached from the statics.
    pub shared: OnceLock<Reached>,
    /// How many places of the methods make objects with each constructor.
    made: OnceLock<HashMap<MethodKey, usize>>,
}

/// The names that all of them start with: those of the families, and of the parts of what the program
/// shares.
#[derive(Default)]
pub struct Named {
    pub families: HashMap<usize, String>,
    pub shares: HashMap<(String, String), (String, String)>,
    pub share_types: BTreeMap<String, String>,
    pub(super) taken: HashMap<String, Names>,
}

impl Common {
    fn new(p: &Closed, f: &Facts, plan: &Plan) -> Common {
        let of = |c: &String| {
            let fields = p.classes.get(c).into_iter().flat_map(|k| &k.fields);
            fields.filter_map(|x| f.fields.get(&(c.clone(), x.name.clone())).copied()).collect::<Vec<_>>()
        };
        Common {
            statics: p.statics.iter().map(|s| snake(&s.name)).collect(),
            fields: plan.families.iter().map(|family| family.classes.iter().flat_map(of).collect()).collect(),
            shared: OnceLock::new(),
            made: OnceLock::new(),
        }
    }

    /// Whether only one place of the program makes objects with the constructor.
    pub fn made_once(&self, p: &Closed, key: &MethodKey) -> bool {
        let count = || {
            let mut out: HashMap<MethodKey, usize> = HashMap::new();
            let mut see = |e: &Expr| {
                if let (ExprKind::New { ctor, .. }, Type::Class(c, _)) = (&e.kind, &e.ty) {
                    *out.entry((c.clone(), ctor.clone())).or_default() += 1;
                }
            };
            for m in p.methods.values() {
                walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
            }
            out
        };
        self.made.get_or_init(count).get(key) == Some(&1)
    }
}

impl Start {
    pub fn new(p: &Closed, f: &Facts, d: &mut Decisions) -> Arc<Start> {
        d.changed = false;
        d.copied.clear();
        d.calls.take();
        let stores = |r: &&Repair| {
            matches!(
                r,
                Repair::Pool(_)
                    | Repair::PoolNode(_)
                    | Repair::Parts(_)
                    | Repair::Level(..)
                    | Repair::Held(..)
            )
        };
        let from = (d.repairs.iter().filter(stores).cloned().collect(), d.placed.clone());
        if let Some(known) = d.known().start.as_ref().filter(|s| s.from == from) {
            return known.clone();
        }
        let plan = Plan::new(p, f, d);
        let group = |k: &MethodKey| group_of(p, &plan, k);
        let groups: Vec<MethodKey> = p.methods.keys().map(group).collect();
        let known = d.known().failures.as_ref().filter(|(g, _)| *g == groups).map(|(_, f)| f.clone());
        let failures = known.unwrap_or_else(|| {
            let of = crate::failures::Program { p, f, group: &group };
            Arc::new(crate::failures::find(&of))
        });
        d.known().failures = Some((groups, failures.clone()));
        let (told, buffered) = (exceptions::told(p), crate::printing::much(p));
        let known = Arc::default();
        let common = Arc::new(Common::new(p, f, &plan));
        let (names, words) = (Named::default(), HashMap::new());
        let plan = Arc::new(plan);
        let mut start = Start { from, plan, failures, known, told, buffered, common, names, words };
        let mut g = Gen::from(p, f, d, &start);
        g.name_families();
        g.name_shares();
        start.names = Named {
            families: g.names.clone(),
            shares: g.shares.clone(),
            share_types: g.share_types.clone(),
            taken: g.taken.clone(),
        };
        // The sets in this are made of the numbers of this thread, which the others know.
        g.makes(&p.entry);
        g.name_pools();
        start.words = std::mem::take(&mut g.pool_words);
        let start = Arc::new(start);
        d.known().start = Some(start.clone());
        start
    }
}

/// The statics that are worked out with something that the program changes, by these decisions. Whoever
/// reads one is to know that before all of the text is written.
pub fn worked_out(p: &Closed, f: &Facts, d: &Decisions) -> HashSet<(String, String)> {
    let mut d = d.clone();
    let start = Start::new(p, f, &mut d);
    let used = d.known().statics.clone();
    let mut g = Gen::from(p, f, &mut d, &start);
    g.pool_words.clone_from(&start.words);
    g.statics_used = used;
    g.statics();
    d.worked_out
}

/// Writes the functions of these groups, or all that the last text had.
pub fn decide(p: &Closed, f: &Facts, d: &mut Decisions, groups: Option<&HashSet<MethodKey>>) -> usize {
    let start = Start::new(p, f, d);
    let mut wanted = d.known().wanted.clone();
    wanted.retain(|w| {
        let group = match w {
            Wanted::Method(k) => group_of(p, &start.plan, k),
            Wanted::Dispatch(family, method) => {
                let is_there = |f: &Family| f.name == *family && !p.targets(&f.name, method).is_empty();
                if !start.plan.families.iter().any(is_there) {
                    return false;
                }
                (format!("family {family}"), method.clone())
            }
            _ => return false,
        };
        groups.is_none_or(|g| g.contains(&group))
    });
    wanted.sort();
    // Neighbours are alike, in how long they take, too.
    let mut parts: Vec<Vec<Wanted>> = vec![Vec::new(); PARTS.min(wanted.len())];
    let count = wanted.len();
    wanted.into_iter().enumerate().for_each(|(i, w)| parts[i % PARTS].push(w));
    let work: Vec<_> = parts.into_iter().map(|part| (part, d.clone())).enumerate().collect();
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()).min(work.len());
    let (work, numbers) = (Mutex::new(work), spread::numbers());
    let run = || {
        numbers.clone().go_on();
        let mut done = Vec::new();
        loop {
            let next = work.lock().expect("nothing fails while it holds this").pop();
            let Some((i, (part, mut d))) = next else { return done };
            let mut g = Gen::from(p, f, &mut d, &start);
            g.pool_words.clone_from(&start.words);
            part.into_iter().for_each(|w| g.write(w));
            done.push((i, d));
        }
    };
    let mut done = Vec::new();
    std::thread::scope(|s| {
        let threads: Vec<_> = (0..cores).map(|_| s.spawn(|| left::apart(run))).collect();
        for t in threads {
            match t.join() {
                Ok(Ok(some)) => done.extend(some),
                Ok(Err(fault)) => fault.raise(),
                Err(fault) => std::panic::resume_unwind(fault),
            }
        }
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().for_each(|(_, of)| d.join(of));
    count
}
