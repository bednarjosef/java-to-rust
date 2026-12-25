//! Writes functions for what that decides about the program, on all the machine's cores. Each core
//! starts from the same decisions, and what all of them add is put together: decisions are only ever
//! added, so that it does not matter who came to one first. The text itself is of no use.

use super::known::Known;
use super::{Gen, Wanted, exceptions, group_of};
use crate::failures::Failures;
use crate::infer::Facts;
use crate::left;
use crate::plan::{Decisions, Family, Plan, Repair};
use crate::specialize::{Closed, MethodKey};
use crate::spread;
use hashbrown::{HashMap, HashSet};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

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
    /// What the containers in pools are called.
    words: HashMap<String, String>,
}

impl Start {
    pub fn new(p: &Closed, f: &Facts, d: &mut Decisions) -> Arc<Start> {
        d.changed = false;
        d.copied.clear();
        d.calls.take();
        let stores = |r: &&Repair| {
            matches!(r, Repair::Pool(_) | Repair::PoolNode(_) | Repair::Parts(_) | Repair::Level(..))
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
        let mut start =
            Start { from, plan: Arc::new(plan), failures, known, told, buffered, words: HashMap::new() };
        let mut g = Gen::from(p, f, d, &start);
        // The sets in this are made of the numbers of this thread, which the others know.
        g.makes(&p.entry);
        g.name_pools();
        start.words = std::mem::take(&mut g.pool_words);
        let start = Arc::new(start);
        d.known().start = Some(start.clone());
        start
    }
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
