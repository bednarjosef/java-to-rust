//! Has rustc check the program. The generator writes each place in its leanest form, without
//! proving that the borrow checker takes it; where it does not, the marks in the text say which
//! decisions are near the complaint, and the cheapest of them moves to its next form. Every form
//! means the same, so what rustc accepts in the end is right whichever way it got there.

mod apart;
pub mod known_bodies;
mod stepped;

use crate::afresh::Links;
use crate::dressed;
use crate::generate::Wanted;
use crate::generate::closing;
use crate::generate::ids::{self, Pool};
use crate::generate::narrowed::{self, Less};
use crate::generate::{Gen, Written, together};
use crate::generate::{
    added, adders, alike, arms, asides, assured, attempted, branches, cases, caught, certain, chained,
    changed, defaulted, direct, displayed, fields, first, flat, function_names, gathered, goes_last, guarded,
    guards, hashes, holders, iterated, itself, locks, lone, looked, lookups, maker, matched, maybe, methods,
    named, one_name, otherwise, outright, owned, parted, passes_on, peeks, pieces, placed, plainly, repeated,
    root, selected, shorter, spared, spelled, stacks, steady, stripped, sure, syntax, tails, through, twins,
    unbraced, uncopied, unfolded, unlocked, unused, usual, walked, which, whole,
};
use crate::infer::Facts;
use crate::ir::{Overflow, Program};
use crate::left::{self, Open, Place};
use crate::plan::{Decisions, Found, Plan, Repair, User};
use crate::polish::{Texts, Tools};
use crate::specialize::{Closed, MethodKey};
use crate::{Options, Output, Refusal, passed_step, support, trim};
use hashbrown::{HashMap, HashSet};
use known_bodies::{Accepted, Look};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// More rounds than any program needs; each moves some decision, and there are finitely many.
const ROUNDS: usize = 400;

/// How many rounds a large program goes on without having fewer mistakes than before.
const STUCK: usize = 4;

/// With so few complaints left, a large program is written once more from the start by who knows
/// what it shares, which is what comes next anyway.
const ALMOST: usize = 8;

/// The checks that run at the same time.
const WORKERS: usize = 4;
/// With more methods than this, only the functions are written again that a decision matters to.
const SOME: usize = 100;
/// How often rustc is asked at most, by all workers at once, whether the program does without some
/// of its repairs. It is a number and not a time, so that what is written does not depend on how
/// busy the machine is.
const TRIES: usize = 16;
/// The same for a large program.
const FEW: usize = 1;
/// How many rounds it takes at the most to write a large program again.
const AGAIN: usize = 12;

/// Writes the program, and its support library, another way.
type Step<'a> = &'a dyn Fn(&str, Option<String>) -> Option<(String, Option<String>)>;

/// The program as some repairs make it.
#[derive(Default)]
struct Draft {
    repairs: HashSet<Repair>,
    written: Written,
    support: Option<String>,
    /// Some objects are behind an `Rc`, instead of being copied.
    shares: bool,
    /// What it was written by, for a large program.
    decisions: Option<Decisions>,
}

impl Draft {
    fn cost(&self) -> u32 {
        self.repairs.iter().map(cost).sum()
    }
}

struct Oracle<'a> {
    closed: &'a Closed,
    facts: &'a Facts,
    explain: bool,
    checker: Checker,
    /// Whether objects that never change may be shared instead of copied.
    share: Cell<bool>,
    found: Arc<Mutex<Found>>,
    /// The decisions of the last draft of a large program, which the next one starts from.
    last: RefCell<Option<Decisions>>,
    /// Who calls what in it.
    calls: RefCell<HashSet<(User, User)>>,
    /// The repairs of a draft that was refused before rustc saw it.
    refused: RefCell<HashSet<Repair>>,
    goes_on: Cell<bool>,
    large: bool,
}

/// What the program could be written another way for.
pub enum Ask<'a> {
    /// The methods that ask for a pool, and the family that is to be in it if it is one of objects.
    Pool(Option<&'a str>, &'a [&'a MethodKey]),
    /// The kind of arrays that are to be in a pool, by their node.
    Arrays(u32),
    /// Fields, by class and name, that nothing reads.
    Unread(&'a [(String, String)]),
    /// The classes whose objects are compared or shown, and the methods that something asks for: what
    /// else is there, nothing may read.
    Unasked(&'a HashSet<String>, &'a HashSet<MethodKey>),
    /// All the complaints about a draft have been gone through.
    Whole,
}

/// What comes of it.
#[derive(PartialEq)]
pub enum Answer {
    No,
    /// There is another way: nothing comes of this one.
    Yes,
    /// There is, once the other complaints have been gone through.
    Later,
}

/// Writes the program and has rustc check it, until there is nothing left to say.
///
/// `instead` says whether it has another way to write the program: then nothing comes of this one.
pub fn settle(
    program: &Program,
    closed: &Closed,
    facts: &Facts,
    options: &Options,
    known: &mut HashSet<Repair>,
    instead: &mut dyn FnMut(Ask) -> Answer,
) -> Result<Option<Output>, Refusal> {
    let output = |main: String, support: Option<String>, open: Vec<Open>| Output {
        name: crate_name(&program.entry.0),
        files: crate::included(&closed.resources, &main),
        main,
        support,
        modules: Vec::new(),
        overflow_checks: program.overflow == Overflow::Trap,
        open,
        longer: longer(closed),
    };
    let open = |draft: &Draft| {
        let mut open = left::open(program, closed);
        for o in &mut open {
            o.function = draft.written.functions.get(&o.method).map(|n| methods::unmarked(n));
        }
        open
    };
    let checker = Checker::new(closed)?;
    let _unchanged = closed.unchanged();
    let (share, found) = (Cell::new(true), Arc::default());
    let large = closed.methods.len() > crate::MANY;
    let (explain, last, calls) = (options.explain, RefCell::default(), RefCell::default());
    let oracle = Oracle {
        closed,
        facts,
        explain,
        checker,
        share,
        found,
        last,
        calls,
        refused: RefCell::default(),
        goes_on: Cell::new(large),
        large,
    };
    if options.unchecked {
        let draft = oracle.draft(HashSet::new(), &mut |_| Answer::No)?.done();
        let open = open(&draft);
        return Ok(Some(output(
            format(&methods::unmarked(&without_marks(&draft.written.main))),
            draft.support,
            open,
        )));
    }
    let enough = if large { ALMOST } else { 0 };
    let mut repaired = oracle.repaired(std::mem::take(known), &HashSet::new(), ROUNDS, enough, instead);
    // Whether it was written again by who knows what it shares, and whether that is what there is now.
    let mut again = None;
    if let Ok(Repaired::Almost(repairs)) = repaired {
        let better = oracle.known_better(&repairs);
        again = Some(better.is_some());
        repaired = match better {
            Some((draft, checked)) if oracle.reads_less(&draft, &checked, instead) => {
                Ok(Repaired::Instead(draft.repairs))
            }
            Some((draft, checked)) => Ok(Repaired::Fine(draft, checked)),
            None => {
                oracle.last.take();
                oracle.repaired(repairs, &HashSet::new(), ROUNDS, 0, instead)
            }
        };
    }
    if repaired.is_err() {
        *known = oracle.refused.take();
    }
    let mut repaired = repaired?;
    // In a large program, what is refused is left open instead.
    if let Repaired::Refused(draft, _) = &repaired
        && draft.shares
        && !large
    {
        oracle.say(|| "nothing is shared".to_string());
        oracle.share.set(false);
        repaired = oracle.repaired(HashSet::new(), &HashSet::new(), ROUNDS, 0, instead)?;
    }
    let (draft, checked) = match repaired {
        Repaired::Fine(draft, checked) => (draft, checked),
        Repaired::Almost(_) => unreachable!("nobody asked for that"),
        Repaired::Instead(repairs) => {
            *known = repairs;
            return Ok(None);
        }
        Repaired::Refused(draft, errors) => {
            *known = draft.repairs.clone();
            let kept =
                std::env::temp_dir().join(format!("central-refused-{}.rs", crate_name(&program.entry.0)));
            let _ = std::fs::write(&kept, &draft.written.main);
            let texts: Vec<&str> = errors.iter().take(5).map(|e| e.rendered.as_str()).collect();
            let places = errors.iter().map(|e| place(&draft.written, e)).collect();
            return Err(Refusal::Mistake(
                format!("rustc refuses what was written ({}):\n{}", kept.display(), texts.join("\n")),
                places,
            ));
        }
    };
    let better = if large && again.is_none() { oracle.known_better(&draft.repairs) } else { None };
    let (draft, checked) = match better {
        Some(better) => better,
        None if again == Some(true) => (draft, checked),
        None => oracle.reconsidered(draft, checked)?,
    };
    oracle.goes_on.set(false);
    passed_step("what the program does without");
    let open = open(&draft);
    let rooted = oracle.rooted(&draft);
    let (mut main, mut support, pools) = oracle.finished(draft, checked, None)?;
    if let Some((draft, checked, class)) = rooted {
        let (other, with, pools) = oracle.finished(draft, checked, Some(&class))?;
        let flat = pools.iter().find(|p| p.of == class).and_then(|p| root::flattened(&other, p, &pools));
        let (flat, with) = match flat {
            Some(flat) => (oracle.settled(flat, &with)?, with),
            None => (None, None),
        };
        match flat {
            Some(flat) => (main, support) = (flat, with),
            None => oracle.say(|| format!("{class} does not hold what is shared")),
        }
    }
    let known = oracle.spares(&main).then(|| (main.clone(), support.clone()));
    let mut texts = oracle.written_well(main, support, &pools)?;
    crate::passes_took();
    let checker = &oracle.checker;
    let mut tools = Tools::new(&checker.directory, crate::kinds::externs(&texts.main)?, &checker.accepted);
    // This is also the first look at all of a program of which rustc only saw some at a time.
    let mut seen = crate::polish::look(&tools, &texts, true);
    if let Some((main, support)) = known
        && seen.as_ref().is_none_or(|s| !s.builds)
        && !oracle.holds(&texts)?
    {
        checker.spares.set(false);
        texts = oracle.written_well(main, support, &pools)?;
        tools = Tools::new(&checker.directory, crate::kinds::externs(&texts.main)?, &checker.accepted);
        seen = crate::polish::look(&tools, &texts, true);
    }
    let texts = crate::polish::polished(&tools, texts, seen);
    passed_step("the advice of clippy");
    let texts = oracle.once_more(texts)?;
    passed_step("what the advice leads to");
    Ok(Some(output(texts.main, texts.support, open)))
}

/// Where an error is, and what it is about.
type Places = Vec<(usize, usize)>;

/// Which of the changes that an act has marked in a text rustc has something against, by its errors, in
/// which round.
type Refuses<'a> = &'a dyn Fn(&str, &[&Places], usize) -> Vec<usize>;

/// Gives the program with other functions, all but the refused ones, and which are new.
type Act<'a> = &'a dyn Fn(&str, &HashSet<String>) -> Option<(String, HashSet<String>)>;

/// What comes of writing a program.
enum Drafted {
    Done(Box<Draft>),
    /// There is another way to write the program; and the decisions that were moved so far.
    Instead(HashSet<Repair>),
}

impl Drafted {
    /// The text, where nobody has another way.
    fn done(self) -> Draft {
        match self {
            Drafted::Done(draft) => *draft,
            Drafted::Instead(_) => unreachable!("nobody has another way"),
        }
    }
}

/// What becomes of a program whose decisions are moved until rustc accepts it.
enum Repaired {
    Fine(Draft, Checked),
    /// Few enough complaints are left, and this is what the next text would be written with.
    Almost(HashSet<Repair>),
    /// The last draft, and what is wrong with it.
    Refused(Draft, Vec<Complaint>),
    /// There is another way to write the program; and the decisions that were moved so far.
    Instead(HashSet<Repair>),
}

/// The program and its support library.
type Text = (String, Option<String>);

impl Oracle<'_> {
    fn say(&self, text: impl FnOnce() -> String) {
        if self.explain {
            eprintln!("{}", text());
        }
    }

    /// Writes the program until writing it changes none of the decisions it is written by.
    fn links(&self, decisions: &Decisions) -> Links {
        Links::find(self.closed, self.facts, &Plan::new(self.closed, self.facts, decisions))
    }

    /// The text by these decisions and what else they come to. `instead` is asked early on whether what
    /// a large program does not need changes it, and about containers in a pool as soon as there are any.
    fn draft(
        &self,
        repairs: HashSet<Repair>,
        instead: &mut dyn FnMut(Ask) -> Answer,
    ) -> Result<Drafted, Refusal> {
        let (share, found) = (self.share.get(), self.found.clone());
        // What a repair needs of the other decisions is found again only where few have to be.
        // Where other objects are shared than before, what the methods need of them is another matter.
        let pools = |repairs: &HashSet<Repair>| {
            let pools = |r: &&Repair| matches!(r, Repair::Pool(_) | Repair::PoolNode(_) | Repair::Several(_));
            repairs.iter().filter(pools).cloned().collect::<HashSet<_>>()
        };
        let goes_on = |last: &Decisions| self.goes_on.get() && pools(&last.repairs) == pools(&repairs);
        let last = self.last.take().filter(goes_on).unwrap_or_default();
        let mut before = pools(&repairs);
        let given = repairs.clone();
        let goes_on = !last.repairs.is_empty()
            && !found.lock().expect("nothing fails while it holds this").wanted.is_empty();
        let mut old = last.clone();
        let mut decisions = Decisions { repairs, share, found, ..last };
        // From the start, but with the repairs.
        let again =
            |d: Decisions| Decisions { repairs: d.repairs, share, found: d.found, ..Decisions::default() };
        let mut calls = self.calls.take();
        let mut links: Option<Links> = None;
        // The functions to write, or `None` for all of them.
        let mut some = None;
        let by_parts = self.closed.methods.len() > SOME;
        if goes_on && by_parts {
            some = links.insert(self.links(&decisions)).affected(&old, &decisions);
        }
        // Whether writing the functions of the last text has shown nothing new.
        let mut settled = !by_parts || decisions.known().wanted.is_empty();
        // Any text of the program is about the same things, also the first one.
        let mut ask = self.large;
        for _ in 0..ROUNDS {
            if !settled {
                old = decisions.clone();
                let groups = some.take();
                if groups.is_none() {
                    calls.clear();
                }
                let n = together::decide(self.closed, self.facts, &mut decisions, groups.as_ref());
                decisions.spread_world(&mut calls);
                crate::passed_step(&format!("  {n} functions again"));
                if decisions.changed {
                    let links = links.get_or_insert_with(|| self.links(&decisions));
                    some = links.affected(&old, &decisions);
                } else if pools(&decisions.repairs) != before {
                    before = pools(&decisions.repairs);
                    decisions = again(decisions);
                } else {
                    settled = true;
                    decisions.worked_out = together::worked_out(self.closed, self.facts, &decisions);
                }
                continue;
            }
            if by_parts {
                old = decisions.clone();
            }
            calls.clear();
            let written = Gen::new(self.closed, self.facts, &mut decisions).finish();
            decisions.spread_world(&mut calls);
            crate::passed_step(&format!("  a draft, with {} decisions", decisions.count()));
            if written.is_ok() {
                let mut other = false;
                if std::mem::take(&mut ask) {
                    let (looked_at, asked) = self.asked(&decisions);
                    other = instead(Ask::Unasked(&looked_at, &asked)) == Answer::Yes;
                }
                // What is in a pool now is so in the last text as well.
                other |= tied(&decisions.repairs, instead);
                // In a small one, so is another way to write the program for the objects in one.
                if !other && !self.large {
                    other = pooled(decisions.repairs.difference(&given), &[], instead);
                }
                if other {
                    return Ok(Drafted::Instead(decisions.repairs));
                }
            }
            if !decisions.changed {
                if pools(&decisions.repairs) != before {
                    // The text asked for more pools itself: what it decided before that is not what
                    // it needs now, nor is what it refused.
                    before = pools(&decisions.repairs);
                    decisions = again(decisions);
                    continue;
                }
                if written.is_err() {
                    self.refused.replace(decisions.repairs.clone());
                }
                let written = written?;
                // A copy that some text asked for can be gone from the last one.
                let (copied, tried) = (&decisions.copied, &decisions.alone);
                let alone = |c: &&String| !copied.contains(*c) && !tried.contains(*c);
                let alone: Vec<String> = decisions.shared.iter().filter(alone).cloned().collect();
                if !alone.is_empty() {
                    decisions.shared.retain(|c| !alone.contains(c));
                    decisions.alone.extend(alone);
                    continue;
                }
                let support = support::text(&written.helpers, &written.main);
                let shares = !decisions.shared.is_empty();
                let repairs = decisions.repairs.clone();
                let decisions = by_parts.then_some(decisions);
                if self.goes_on.get() {
                    self.last.replace(decisions.clone());
                    self.calls.replace(calls);
                }
                return Ok(Drafted::Done(Box::new(Draft { repairs, written, support, shares, decisions })));
            }
            if by_parts {
                self.say(|| format!("the draft moved others: {}", decisions.others(&old).join(", ")));
                settled = false;
                if pools(&decisions.repairs) != before {
                    // What the methods need of what is shared is found with that known.
                    before = pools(&decisions.repairs);
                    decisions = again(decisions);
                    continue;
                }
                some = links.get_or_insert_with(|| self.links(&decisions)).affected(&old, &decisions);
            }
        }
        Err(Refusal::mistake("the decisions about the program do not settle"))
    }

    /// The classes whose objects the draft looks at as a whole, and the methods that it asks for.
    fn asked(&self, decisions: &Decisions) -> (HashSet<String>, HashSet<MethodKey>) {
        let plan = Plan::new(self.closed, self.facts, decisions);
        let known = decisions.known();
        let mut families = HashSet::new();
        let mut methods = HashSet::new();
        for w in &known.wanted {
            match w {
                Wanted::Method(k) => _ = methods.insert(k.clone()),
                Wanted::Display(f)
                | Wanted::Order(f)
                | Wanted::Equal(f)
                | Wanted::Hash(f)
                | Wanted::HashCode(f) => _ = families.insert(*f),
                _ => {}
            }
        }
        let classes = plan.family_of.iter().filter(|(_, f)| families.contains(*f));
        (classes.map(|(c, _)| c.clone()).collect(), methods)
    }

    /// Moves decisions, but none of `banned`, until rustc accepts the program. With no more than
    /// `enough` complaints left that ask for nothing which stays, that is as good as done.
    fn repaired(
        &self,
        mut repairs: HashSet<Repair>,
        banned: &HashSet<Repair>,
        rounds: usize,
        enough: usize,
        instead: &mut dyn FnMut(Ask) -> Answer,
    ) -> Result<Repaired, Refusal> {
        // The methods that rustc complained about: other forms of what they do can ask for a pool.
        let mut blamed: Vec<MethodKey> = Vec::new();
        // The fewest complaints so far, and the round that had them.
        let mut fewest = (usize::MAX, 0);
        let mut last = usize::MAX;
        // How many of the last rounds found something wrong with each method.
        let mut wrong: HashMap<MethodKey, usize> = HashMap::new();
        for round in 0..rounds {
            let before = repairs.clone();
            let mut early = |ask: Ask| if round == 0 { instead(ask) } else { Answer::No };
            let draft = match self.draft(repairs, &mut early)? {
                Drafted::Done(draft) => *draft,
                Drafted::Instead(repairs) => return Ok(Repaired::Instead(repairs)),
            };
            if tied(&draft.repairs, instead) {
                return Ok(Repaired::Instead(HashSet::new()));
            }
            if pooled(draft.repairs.difference(&before), &blamed.iter().collect::<Vec<_>>(), instead) {
                return Ok(Repaired::Instead(HashSet::new()));
            }
            let mut checked = self.checker.check(&[&draft], Of::Errors)?.pop().expect("one for the draft");
            if checked.errors.is_empty() {
                // A build also follows constants through the operations, and refuses those that overflow.
                checked = self.checker.check(&[&draft], Of::Build)?.pop().expect("one for the draft");
            }
            self.say(|| format!("round {round}: {} errors from rustc", checked.errors.len()));
            if checked.errors.is_empty() {
                if self.reads_less(&draft, &checked, instead) {
                    return Ok(Repaired::Instead(draft.repairs));
                }
                return Ok(Repaired::Fine(draft, checked));
            }
            let marks = marks(&draft.written.main);
            let places = written_at(&draft.written, &marks);
            let methods_at = |e: &Complaint| -> Vec<&MethodKey> {
                let at = e.spans.first().map_or(0, |s| s.0);
                innermost(&places, at).into_iter().flat_map(|(_, methods)| *methods).collect()
            };
            let again = |k: &MethodKey| (k.clone(), wrong.get(k).copied().unwrap_or(0) + 1);
            wrong = checked.errors.iter().flat_map(methods_at).map(again).collect();
            blamed = checked.errors.iter().flat_map(methods_at).cloned().collect();
            blamed.dedup();
            // Two complaints about one place want one remedy: each is led to what this text can move.
            repairs = draft.repairs.clone();
            let mut moved = false;
            let mut found: Vec<(&Complaint, Option<Repair>)> = checked
                .errors
                .iter()
                .map(|e| (e, remedy(&draft.written, &marks, &places, e, &draft.repairs, banned)))
                .collect();
            // One cause can bring several complaints. Objects go to a pool only for those that are
            // left once what is cheaper has been tried, and no longer helps.
            let light = |r: &Option<Repair>| r.as_ref().is_some_and(|r| cost(r) < POOL);
            let helped = checked.errors.len() < std::mem::replace(&mut last, checked.errors.len());
            if helped && found.iter().any(|(_, r)| light(r)) {
                found.retain(|(_, r)| r.is_none() || light(r));
            }
            let lines = |e: &Complaint| {
                let text = &draft.written.main;
                let line = |at: usize| {
                    let start = text[..at].rfind('\n').map_or(0, |n| n + 1);
                    text[start..].lines().next().unwrap_or_default().to_string()
                };
                let mut at: Vec<String> = e.spans.iter().take(3).map(|s| line(s.0)).collect();
                at.dedup();
                // What has been tried there already, or cannot be.
                let tried = |line: &String| {
                    let marks = marks_in(line).into_iter().filter_map(|n| draft.written.marks.get(n));
                    let how = |r: &Repair| match () {
                        () if draft.repairs.contains(r) => "tried",
                        () if banned.contains(r) => "refused",
                        () => "open",
                    };
                    marks.map(|r| format!("\n      {}: {r:?}", how(r))).collect::<String>()
                };
                at.iter()
                    .map(|line| format!("{line}{}", tried(line)))
                    .collect::<Vec<_>>()
                    .join("\n      and: ")
            };
            // How often each thing is said: one loan that lasts too long can be in the way of all of a function.
            let mut said: HashMap<(&str, Option<Repair>), usize> = HashMap::new();
            for (e, r) in &found {
                *said.entry((e.message.lines().next().unwrap_or(""), r.clone())).or_default() += 1;
            }
            for (e, r) in found {
                let first = e.message.lines().next().unwrap_or("");
                let moved_away = first.contains("moved value") && matches!(r, None | Some(Repair::Clone(_)));
                let family = r.as_ref().and_then(shares).or(moved_away.then_some(None));
                // Where nothing else helps, another name for the place can.
                let family = family.or((r.is_none() && e.borrows).then_some(None));
                let answer = family.map_or(Answer::No, |family| instead(Ask::Pool(family, &methods_at(e))));
                if answer != Answer::No {
                    self.say(|| format!("  {first} -> another way"));
                }
                match answer {
                    Answer::Yes => return Ok(Repaired::Instead(HashSet::new())),
                    Answer::Later => continue,
                    Answer::No => {}
                }
                match r {
                    Some(r) => {
                        if let Some(times) = said.remove(&(first, Some(r.clone()))) {
                            self.say(|| format!("  {times} times: {first} -> {r:?}\n    for: {}", lines(e)));
                        }
                        if let Repair::Clone(_) = r {
                            repairs.extend(lent_with(&draft.written, &marks, e, &r));
                        }
                        moved |= repairs.insert(r);
                    }
                    None => self.say(|| format!("  {first}\n    no remedy: {}", lines(e))),
                }
            }
            if instead(Ask::Whole) == Answer::Yes {
                return Ok(Repaired::Instead(repairs));
            }
            if moved && checked.errors.len() <= enough && !repairs.difference(&draft.repairs).any(stays) {
                return Ok(Repaired::Almost(repairs));
            }
            if checked.errors.len() < fewest.0 {
                fewest = (checked.errors.len(), round);
            }
            // Where only loans are in the way, what is worked out while something is lent can go before it.
            if !moved
                && checked.errors.iter().all(|e| e.borrows)
                && let Some(main) = self.settled(draft.written.main.clone(), &draft.support)?
            {
                let mut draft = draft;
                draft.written.main = main;
                let checked = self.checker.check(&[&draft], Of::Build)?.pop().expect("one for the draft");
                if checked.errors.is_empty() {
                    return Ok(Repaired::Fine(draft, checked));
                }
                return Ok(Repaired::Refused(draft, checked.errors));
            }
            // In a large program each round takes long, and what is left can be left open.
            let stuck = self.large && round >= fewest.1 + STUCK;
            // Nothing else helps: whoever only looks at something gets a value of its own instead.
            if !moved || stuck {
                let held = draft.written.borrowed.iter().map(|(c, x)| Repair::Held(c.clone(), x.clone()));
                let held: Vec<Repair> =
                    held.filter(|r| !banned.contains(r) && !draft.repairs.contains(r)).collect();
                if !held.is_empty() {
                    self.say(|| format!("  without the loans of {held:?}"));
                    repairs.extend(held);
                    continue;
                }
            }
            if !moved || stuck || round + 1 == rounds {
                // What only came up lately may still find its form without the rest.
                let old = |e: &Complaint| methods_at(e).iter().any(|k| wrong[*k] >= STUCK);
                let some = if stuck && moved && checked.errors.iter().any(old) {
                    checked.errors.iter().filter(|e| old(e)).cloned().collect()
                } else {
                    checked.errors.clone()
                };
                return Ok(Repaired::Refused(draft, some));
            }
        }
        Err(Refusal::mistake("the decisions about the program do not settle"))
    }

    /// The program written again by someone who knows from the start what is shared: what the places
    /// around it needed before that was known may be needless.
    fn known_better(&self, best: &HashSet<Repair>) -> Option<(Draft, Checked)> {
        let kept: HashSet<Repair> = best.iter().filter(|r| stays(r)).cloned().collect();
        self.last.take();
        let again = self.repaired(kept, &HashSet::new(), AGAIN, 0, &mut |_| Answer::No);
        let Ok(Repaired::Fine(draft, checked)) = again else { return None };
        let costs: u32 = best.iter().map(cost).sum();
        self.say(|| format!("known from the start, it costs {} for {costs}", draft.cost()));
        (draft.cost() < costs).then_some((draft, checked))
    }

    /// Whether there is another way to write the program as nothing reads some of its fields.
    fn reads_less(&self, draft: &Draft, checked: &Checked, instead: &mut dyn FnMut(Ask) -> Answer) -> bool {
        let unread = checked.unread.iter().filter_map(|f| draft.written.fields.get(f));
        let unread: Vec<(String, String)> = unread.flatten().cloned().collect();
        let less = !unread.is_empty() && instead(Ask::Unread(&unread)) == Answer::Yes;
        if less {
            self.say(|| format!("nothing reads {unread:?}"));
        }
        less
    }

    /// Takes back the repairs that the program does without: those that a later one made needless,
    /// and those that never were the remedy.
    fn reconsidered(&self, mut best: Draft, mut accepted: Checked) -> Result<(Draft, Checked), Refusal> {
        let mut tries = 0;
        let most = if self.large { FEW } else { TRIES };
        // What wraps around has to stay: only a build can tell.
        let mut open: Vec<Repair> =
            best.repairs.iter().filter(|r| !matches!(r, Repair::Wrap(_))).cloned().collect();
        // The costliest first, and always in the same order.
        open.sort_by_cached_key(|r| (cost(r), format!("{r:?}")));
        let mut groups: Vec<Vec<Repair>> = Vec::new();
        let size = open.len().div_ceil(32);
        while !open.is_empty() {
            groups.push(open.split_off(open.len().saturating_sub(size.max(1))));
        }
        groups.reverse();
        let mut needed: Vec<Repair> = Vec::new();
        while !groups.is_empty() && tries < most {
            tries += 1;
            let tried = groups.split_off(groups.len().saturating_sub(WORKERS));
            let mut drafts = Vec::new();
            for group in tried.into_iter().rev() {
                let mut fewer = best.repairs.clone();
                group.iter().for_each(|r| {
                    fewer.remove(r);
                });
                // In a large program, most of what was decided for the best one holds without them.
                self.last.replace(best.decisions.clone());
                let draft = self.draft(fewer, &mut |_| Answer::No).map(Drafted::done);
                // Writing the program can ask for a repair by itself.
                match draft {
                    Ok(draft) if draft.cost() < best.cost() => drafts.push((group, draft)),
                    _ => needed.extend(group),
                }
            }
            let checked = self.checker.check(&drafts.iter().map(|(_, d)| d).collect::<Vec<_>>(), Of::All)?;
            let mut better = None;
            // Alone each of them would do; whether they all do with the other one gone, too, is next.
            let mut fine: Vec<Repair> = Vec::new();
            for ((group, draft), checked) in drafts.into_iter().zip(checked) {
                if !checked.errors.is_empty() {
                    if group.len() == 1 {
                        needed.extend(group);
                    } else {
                        let (a, b) = group.split_at(group.len() / 2);
                        groups.extend([a.to_vec(), b.to_vec()]);
                    }
                } else if better.is_none() {
                    self.say(|| format!("does without {group:?}"));
                    better = Some((draft, checked));
                } else {
                    fine.extend(group);
                }
            }
            groups.extend((!fine.is_empty()).then_some(fine));
            if let Some((draft, checked)) = better {
                (best, accepted) = (draft, checked);
            }
        }
        // For the heaviest, other remedies may do.
        needed.retain(|r| cost(r) >= HEAVY);
        for r in needed {
            if tries >= most || !best.repairs.contains(&r) {
                continue;
            }
            tries += 2;
            let mut fewer = best.repairs.clone();
            fewer.remove(&r);
            let banned = HashSet::from([r.clone()]);
            if let Ok(Repaired::Fine(draft, checked)) =
                self.repaired(fewer, &banned, 6, 0, &mut |_| Answer::No)
                && draft.cost() < best.cost()
            {
                self.say(|| format!("does better without {r:?}"));
                (best, accepted) = (draft, checked);
            }
        }
        Ok((best, accepted))
    }

    /// The accepted program as someone would write it, and in rustfmt's form.
    fn written_well(&self, main: String, support: Option<String>, pools: &[Pool]) -> Result<Texts, Refusal> {
        let (main, support) = self.acts(main, support, pools)?;
        let texts = std::thread::scope(|s| {
            let support = s.spawn(|| support.map(|text| format(&trim::merged(&text))));
            let main = format(&without_marks(&main));
            Texts { main, support: support.join().expect("formatting does not panic") }
        });
        passed_step("the format");
        Ok(texts)
    }

    /// What the advice has made simpler can be a case for some of the steps again.
    fn once_more(&self, texts: Texts) -> Result<Texts, Refusal> {
        let certain: Step = &|main, support| Some((certain::certain(main, &HashSet::new())?, support));
        let assured: Step = &|main, support| Some((assured::assured(main)?, support));
        let sure: Step = &|main, support| Some((sure::sure(main)?, support));
        let guarded: Step = &|main, support| Some((guarded::guarded(main)?, support));
        let repeated: Step = &|main, support| Some((repeated::repeated(main)?, support));
        let plain: Step = &|main, support| Some((plainly::plainly(main)?, support));
        let maybe: Step = &|main, support| Some((maybe::maybe(main)?, support));
        let one_name: Step = &|main, support| Some((one_name::one_name(main)?, support));
        let again = [certain, assured, sure, guarded, repeated, plain, maybe, one_name];
        let (main, support) = self.stepped(texts.main.clone(), texts.support.clone(), &[(&again, false)])?;
        let main = self.where_fine(main, &support, &dressed::counted)?;
        let main = self.where_fine(main, &support, &dressed::owned)?;
        let main = self.where_fine(main, &support, &dressed::taking)?;
        let main = self.where_fine(main, &support, &defaulted::defaulted)?;
        let in_hex: Act = &|main, refused| dressed::in_hex(main, &self.closed.hex, refused);
        let main = self.where_fine(main, &support, in_hex)?;
        let main = self.used(main, &support)?;
        let uncalled: Step = &|main, support| Some((unused::uncalled(main)?, support));
        let (main, support) = self.but_refused((main, support), uncalled)?;
        let new = Texts { main: format(&main), support: support.map(|s| format(&s)) };
        let holds = new.main == texts.main || !self.spares(&new.main) || self.holds(&new)?;
        Ok(if holds { new } else { texts })
    }

    /// The program without what nothing uses.
    fn used(&self, main: String, support: &Option<String>) -> Result<String, Refusal> {
        self.where_fine(main, support, &|main, refused| unused::unused(main, support.as_deref(), refused))
    }

    /// Whether rustc is only asked about some of a program with this text at a time.
    fn spares(&self, main: &str) -> bool {
        self.checker.spares.get() && main.len() > known_bodies::LARGE
    }

    /// Whether rustc accepts all of the program.
    fn holds(&self, texts: &Texts) -> Result<bool, Refusal> {
        let written = Written { main: texts.main.clone(), ..Written::default() };
        let draft = Draft { written, support: texts.support.clone(), ..Draft::default() };
        let checked = self.checker.check(&[&draft], Of::All)?.pop().expect("one for the draft");
        if let Some(first) = checked.errors.first() {
            self.say(|| format!("with all that rustc has to say, it does not hold: {}", first.rendered));
        }
        Ok(checked.errors.is_empty())
    }

    /// The steps to that, each of which rustc agrees to.
    fn acts(&self, main: String, support: Option<String>, pools: &[Pool]) -> Result<Text, Refusal> {
        let main = self.held(main, &support, pools)?;
        passed_step("objects held by what knows of them");
        let main = syntax::joined(&main).unwrap_or(main);
        let (main, support) = self.indexed(main, support, pools)?;
        passed_step("objects found by their ids");
        let taken: Step = &|main, support| Some((locks::taken(main)?, support));
        let main = self.but_refused((main, support.clone()), taken)?.0;
        let main = self.where_fine(main, &support, &unfolded::unfolded)?;
        passed_step("statements of their own");
        let main = self.where_fine(main, &support, &arms::unpacked::unpacked)?;
        passed_step("objects taken apart");
        let main = self.armed(main, &support)?;
        passed_step("patterns");
        let main = self.where_fine(main, &support, &parted::parted)?;
        passed_step("methods of the parts that they are about");
        let main = self.narrowed(main, &support, pools)?;
        passed_step("functions that take what they need");
        let main = self.used(main, &support)?;
        passed_step("what nothing uses");
        let statics: Vec<(String, String)> =
            self.closed.statics.iter().map(|s| (s.class.clone(), s.name.clone())).collect();
        let statics: Vec<_> = statics.into_iter().filter(|(c, _)| !self.closed.lone.contains(c)).collect();
        let whole = crate::only::whole(self.closed);
        let main = named::named(&main, pools, &statics, &whole, &self.closed.entry.0).unwrap_or(main);
        let main = named::plain(&main).unwrap_or(main);
        let world = self.closed.classes.values().any(|c| c.short == "World");
        let main = if world { named::returned(&main).unwrap_or(main) } else { main };
        let repeated: Step = &|main, support| Some((repeated::repeated(main)?, support));
        let elements: Step = &|main, support| Some((steady::elements(main, &HashSet::new())?, support));
        // What a part of a thing gets a name for is asked of the thing's own name.
        let (main, support) = self.stepped(main, support, &[(&[repeated, elements], false)])?;
        let main = self.uncopied(main, &support)?;
        passed_step("loans instead of copies");
        let main = self.outright(main, &support)?;
        passed_step("names for what is there");
        let main = self.where_fine(main, &support, &iterated::iterated)?;
        passed_step("iterators");
        let certain: Step = &|main, support| Some((certain::certain(main, &HashSet::new())?, support));
        let chained: Step = &|main, support| Some((chained::chained(main)?, support));
        let assured: Step = &|main, support| Some((assured::assured(main)?, support));
        let sure: Step = &|main, support| Some((sure::sure(main)?, support));
        let guarded: Step = &|main, support| Some((guarded::guarded(main)?, support));
        let branches: Step = &|main, support| Some((branches::branches(main)?, support));
        let adders: Step = &|main, support| Some((adders::adders(main)?, support));
        let selected: Step = &|main, support| Some((selected::selected(main)?, support));
        let peeks: Step = &|main, support| Some((peeks::peeks(main)?, support));
        let made: Step = &|main, support| Some((maker::made(main, true)?, support));
        let made_by_steps: Step = &|main, support| Some((maker::made(main, false)?, support));
        let usual: Step = &|main, support| Some((usual::usual(main)?, support));
        let whole: Step = &|main, support| Some((whole::whole(main)?, support));
        let steady: Step = &|main, support| Some((steady::steady(main, &HashSet::new())?, support));
        let shown: Step = &|main, support| Some((steady::parts(main, &HashSet::new())?, support));
        let lent: Step = &|main, support| Some((steady::lent(main, &HashSet::new())?, support));
        let shared_lent: Step =
            &|main, support| Some((steady::shared(main, true, &HashSet::new())?, support));
        let shared: Step = &|main, support| Some((steady::shared(main, false, &HashSet::new())?, support));
        let cases: Step = &|main, support| Some((cases::cases(main, &HashSet::new())?, support));
        let gathered: Step = &|main, support| Some((gathered::gathered(main)?, support));
        let direct: Step = &|main, support| Some((direct::direct(main)?, support));
        let flat: Step = &|main, support| Some((flat::flat(main)?, support));
        let shorter: Step = &|main, support| Some((shorter::shorter(main)?, support));
        let otherwise: Step = &|main, support| Some((otherwise::otherwise(main)?, support));
        let attempted: Step = &|main, support| Some((attempted::attempted(main)?, support));
        let caught: Step = &|main, support| Some((caught::caught(main)?, support));
        let tails: Step = &|main, support| Some((tails::tails(main)?, support));
        let guards: Step = &|main, support| Some((guards::guarded(main, &HashSet::new())?, support));
        let lookups: Step = &|main, support| Some((lookups::lookups(main)?, support));
        let changed: Step = &|main, support| Some((changed::changed(main)?, support));
        let names: Step = &|main, support| Some((function_names::function_names(main)?, support));
        let unlocked: Step = &|main, support| Some((unlocked::unlocked(main)?, support));
        let released: Step = &|main, support| Some((locks::released(main)?, support));
        let one_name: Step = &|main, support| Some((one_name::one_name(main)?, support));
        let asides: Step = &|main, support| Some((asides::asides(main)?, support));
        let lone: Step = &|main, support| Some((lone::lone(main)?, support));
        let plain: Step = &|main, support| Some((plainly::plainly(main)?, support));
        let pieces: Step = &|main, support| Some((pieces::pieces(main)?, support));
        let looked: Step = &|main, support| Some((looked::looked(main)?, support));
        let stripped: Step = &|main, support| Some((stripped::stripped(main)?, support));
        let ways = |main: &str, what| Some(through::through(main, what, &HashSet::new())?.0);
        let ways_to: Step = &|main, support| Some((ways(main, through::What::Values)?, support));
        let ways_lent: Step = &|main, support| Some((ways(main, through::What::Loans)?, support));
        let matched: Step = &|main, support| Some((matched::matched(main)?, support));
        let sized: Step = &|main, support| Some((walked::sized(main)?, support));
        let walked: Step = &|main, support| Some((walked::walked(main)?, support));
        let which: Step = &|main, support| Some((which::which(main)?, support));
        let maybe: Step = &|main, support| Some((maybe::maybe(main)?, support));
        let added: Step = &|main, support| Some((added::added(main)?, support));
        let spared: Step = &|main, support| Some((spared::spared(main)?, support));
        let passed_on: Step = &|main, support| Some((passes_on::passed_on(main)?, support));
        let unbraced: Step = &|main, support| Some((unbraced::unbraced(main)?, support));
        let goes_last: Step = &|main, support| Some((goes_last::goes_last(main)?, support));
        let spelled: Step = &|main, support| Some((spelled::spelled(main)?, support));
        let placed: Step = &|main, support| Some((placed::placed(main)?, support));
        let fields: Step = &|main, support| Some((fields::named(main)?, support));
        let kept: Step = &|main, support| Some((fields::kept(main)?, support));
        let defaults: Step = &|main, support| Some((fields::defaults(main)?, support));
        let owned: Step = &|main, support| Some((owned::owned(main)?, support));
        let mostly: Step = &|main, support| Some((usual::mostly(main)?, support));
        let cloned: Step = &|main, support| Some((fields::cloned(main)?, support));
        let steps = [
            passed_on,
            goes_last,
            spared,
            added,
            certain,
            assured,
            peeks,
            made,
            made_by_steps,
            usual,
            whole,
            shown,
            steady,
            unlocked,
            guards,
            elements,
            lent,
            shared_lent,
            shared,
            cases,
            matched,
            changed,
            flat,
            sized,
            gathered,
            walked,
            chained,
            direct,
            attempted,
            caught,
            otherwise,
            shorter,
            tails,
            lookups,
            looked,
            stripped,
            sure,
            guarded,
            repeated,
            branches,
            plain,
        ];
        // Each place that these change is a matter of its own.
        let singly = [ways_to, ways_lent, which, maybe];
        let last = [
            adders, pieces, names, placed, adders, fields, maybe, cloned, kept, fields, defaults, mostly,
            owned, plain, released, one_name, asides, lone, selected, spelled, unbraced,
        ];
        let (main, support) = self.stepped(main, support, &[(&steps, false), (&singly, true)])?;
        // What a step has written in the place of something else can be there several times.
        let main = self.outright(main, &support)?;
        let (mut main, support) = self.stepped(main, support, &[(&last, false)])?;
        for step in [displayed::shown, displayed::displayed, displayed::by_name] {
            main = self.where_fine(main, &support, &step)?;
        }
        passed_step("what failures say");
        let main = self.where_fine(main, &support, &itself::itself)?;
        let main = self.used(main, &support)?;
        let main = self.apart(main, &support)?;
        let main = named::plain(&main).unwrap_or(main);
        let main = plainly::without_gaps(&main).unwrap_or(main);
        let main = plainly::defined_first(&main).unwrap_or(main);
        passed_step("names and constructors");
        Ok((main, support))
    }

    /// The program with names for what is there, but where rustc has something against one.
    fn outright(&self, main: String, support: &Option<String>) -> Result<String, Refusal> {
        let refuses = |text: &str, places: &[&Places], _| {
            places.iter().flat_map(|p| outright::refuses(text, p).into_iter().flatten()).collect()
        };
        self.where_marked(main, support, &outright::outright, &refuses)
    }

    /// The program with loans of what is only looked at, but where rustc has something against one.
    fn uncopied(&self, main: String, support: &Option<String>) -> Result<String, Refusal> {
        const SEARCHED: usize = 4;
        let refuses = |text: &str, places: &[&Places], round| {
            let functions = arms::Functions::of(text);
            let refuses = |p: &&Places| uncopied::refuses(text, p, &functions, round >= SEARCHED);
            places.iter().flat_map(refuses).collect()
        };
        self.where_marked(main, support, &uncopied::uncopied, &refuses)
    }

    /// The program after an act that marks each of its changes, without those that rustc refuses.
    fn where_marked(
        &self,
        main: String,
        support: &Option<String>,
        act: &dyn Fn(&str, &HashSet<usize>) -> Option<String>,
        refuses: Refuses,
    ) -> Result<String, Refusal> {
        let mut refused = HashSet::new();
        for round in 0..12 {
            let Some(text) = act(&main, &refused) else { break };
            let written = Written { main: text, ..Written::default() };
            let draft = Draft { written, support: support.clone(), ..Draft::default() };
            let checked = self.checker.check(&[&draft], Of::Errors)?.pop().expect("one for the draft");
            if checked.errors.is_empty() {
                return Ok(outright::unmarked(&draft.written.main));
            }
            let known = refused.len();
            let places: Vec<Places> =
                checked.errors.iter().map(|e| e.about.iter().chain(&e.spans).copied().collect()).collect();
            checked.errors.iter().for_each(|e| self.say(|| format!("without this: {}", e.rendered)));
            refused.extend(refuses(&draft.written.main, &places.iter().collect::<Vec<_>>(), round));
            if refused.len() == known {
                break;
            }
        }
        Ok(main)
    }

    /// The program if rustc accepts it, with parts of its statements worked out before them where a
    /// borrow is in the way.
    fn settled(&self, main: String, support: &Option<String>) -> Result<Option<String>, Refusal> {
        let mut main = main;
        for _ in 0..8 {
            let written = Written { main, ..Written::default() };
            let draft = Draft { written, support: support.clone(), ..Draft::default() };
            let checked = self.checker.check(&[&draft], Of::Errors)?.pop().expect("one for the draft");
            main = draft.written.main;
            if checked.errors.is_empty() {
                return Ok(Some(main));
            }
            let places: Vec<first::Places> =
                checked.errors.iter().map(|e| e.about.iter().chain(&e.spans).copied().collect()).collect();
            let other = checked.errors.iter().find(|e| !e.borrows);
            let settled = if other.is_none() { first::settled(&main, &places) } else { None };
            let Some(settled) = settled else {
                self.say(|| format!("not settled: {}", other.unwrap_or(&checked.errors[0]).rendered));
                return Ok(None);
            };
            for e in &checked.errors {
                self.say(|| format!("worked out before: {}", e.rendered));
            }
            main = settled;
        }
        Ok(None)
    }

    /// The accepted program with what `act` makes of its functions, but for those that rustc has
    /// something against then.
    fn where_fine(&self, main: String, support: &Option<String>, act: Act) -> Result<String, Refusal> {
        let mut refused = HashSet::new();
        for _ in 0..8 {
            let new = left::tried("a step of the text", || act(&main, &refused)).flatten();
            let Some((other, changed)) = new else { return Ok(main) };
            let written = Written { main: other, ..Written::default() };
            let draft = Draft { written, support: support.clone(), ..Draft::default() };
            let checked = self.checker.check(&[&draft], Of::Errors)?.pop().expect("one for the draft");
            if checked.errors.is_empty() {
                return Ok(draft.written.main);
            }
            let known = refused.len();
            let functions = arms::Functions::of(&draft.written.main);
            for e in &checked.errors {
                self.say(|| format!("not changed: {}", e.rendered));
                let places = e.about.iter().chain(&e.spans);
                let at = places.filter_map(|p| functions.at(p.0));
                refused.extend(at.filter(|f| changed.contains(f)));
            }
            if refused.len() == known {
                break;
            }
        }
        Ok(main)
    }

    /// The accepted program with functions that take the part of everything that they need, and
    /// with what was taken out of its place for the others left there.
    fn narrowed(&self, main: String, support: &Option<String>, pools: &[Pool]) -> Result<String, Refusal> {
        let mut worlds: HashSet<String> = HashSet::from(["World".to_string()]);
        if let Some(file) = syntax::parsed(&main) {
            let types =
                |f: &syn::Fields, p: &Pool| f.iter().any(|f| f.ident.as_ref().is_some_and(|i| *i == p.name));
            for (of, fields) in syntax::all_fields(&file) {
                if pools.iter().any(|p| types(fields, p)) {
                    worlds.insert(of);
                }
            }
        }
        type Act<'a> = &'a dyn Fn(&str, &HashMap<String, Less>) -> Option<(String, HashSet<String>)>;
        let step = |main: String, act: Act| {
            let mut refused: HashMap<String, Less> = HashMap::new();
            for _ in 0..8 {
                let Some((other, changed)) = act(&main, &refused) else { return Ok(main) };
                let written = Written { main: other, ..Written::default() };
                let draft = Draft { written, support: support.clone(), ..Draft::default() };
                let checked = self.checker.check(&[&draft], Of::Errors)?.pop().expect("one for the draft");
                if checked.errors.is_empty() {
                    return Ok(draft.written.main);
                }
                let mut found = HashSet::new();
                let functions = arms::Functions::of(&draft.written.main);
                for e in &checked.errors {
                    self.say(|| format!("not narrowed: {}", e.rendered));
                    let places = e.about.iter().chain(&e.spans);
                    found.extend(places.filter_map(|p| functions.at(p.0)));
                }
                // The functions that they call can be what is wrong, too.
                let mut wrong: HashSet<String> =
                    found.iter().filter(|f| changed.contains(*f)).cloned().collect();
                if wrong.is_empty() {
                    wrong = narrowed::called(&draft.written.main, &found);
                    wrong.retain(|f| changed.contains(f));
                }
                if wrong.is_empty() {
                    break;
                }
                for f in wrong {
                    let less = if refused.contains_key(&f) { Less::Nothing } else { Less::Whole };
                    refused.insert(f, less);
                }
            }
            Ok(main)
        };
        let main = step(main, &|text, refused| narrowed::narrowed(text, &worlds, refused))?;
        let main = step(main, &|text, refused| narrowed::in_place(text, refused))?;
        step(main, &|text, refused| stacks::stacked(text, &refused.keys().cloned().collect()))
    }

    /// The accepted program with patterns for its tests of what objects are, in the functions where
    /// rustc has nothing against it, and without the functions that only read a field for those.
    fn armed(&self, main: String, support: &Option<String>) -> Result<String, Refusal> {
        let mut refused: HashMap<String, arms::Less> = HashMap::new();
        for _ in 0..12 {
            let Some((text, changed)) = arms::armed(&main, &refused) else { return Ok(main) };
            let written = Written { main: text, ..Written::default() };
            let mut draft = Draft { written, support: support.clone(), ..Draft::default() };
            let mut checked = self.checker.check(&[&draft], Of::Errors)?.pop().expect("one for the draft");
            if checked.errors.is_empty() && checked.some {
                checked = self.checker.check(&[&draft], Of::All)?.pop().expect("one for the draft");
            }
            if !checked.errors.is_empty() {
                let functions = arms::Functions::of(&draft.written.main);
                let mut found = HashSet::new();
                for e in &checked.errors {
                    self.say(|| format!("no patterns: {}", e.rendered));
                    let places = e.about.iter().chain(&e.spans);
                    let at = places.filter_map(|p| functions.at(p.0));
                    found.extend(at.filter(|f| changed.contains(f)));
                }
                if found.is_empty() {
                    return Ok(main);
                }
                for f in found {
                    let less = if refused.contains_key(&f) { arms::Less::Nothing } else { arms::Less::Arms };
                    refused.insert(f, less);
                }
                continue;
            }
            for _ in 0..3 {
                let gone = checked.unused.iter().filter(|u| u.0);
                let gone = gone.flat_map(|u| trim::dead(&draft.written.main, u.1));
                let gone = gone.map(|(start, end)| Fix { main: true, start, end, text: String::new() });
                let gone: Vec<Fix> = gone.collect();
                if gone.is_empty() {
                    break;
                }
                let main = trim::without_empty(apply(&draft.written.main, gone));
                let less = Draft {
                    written: Written { main, ..Written::default() },
                    support: support.clone(),
                    ..Draft::default()
                };
                let again = self.checker.check(&[&less], self.less())?.pop().expect("one for the draft");
                if !again.errors.is_empty() {
                    break;
                }
                (draft, checked) = (less, again);
            }
            return Ok(draft.written.main);
        }
        Ok(main)
    }

    /// What rustc is asked about a program without what it did not use. It said that of all that only
    /// such things use as well, and so a large one has little left that nothing uses, for clippy to say.
    fn less(&self) -> Of {
        if self.large { Of::Errors } else { Of::All }
    }

    /// The program with the lists of objects that only one type knows of in that.
    fn held(&self, main: String, support: &Option<String>, pools: &[Pool]) -> Result<String, Refusal> {
        let (mut main, mut refused) = (main, HashSet::new());
        while main.contains("struct World {") {
            let Some((other, class)) = holders::held(&main, pools, &refused) else { break };
            self.say(|| format!("{class} holds its objects itself"));
            match self.settled(other, support)? {
                Some(other) => main = other,
                None => _ = refused.insert(class),
            }
        }
        Ok(main)
    }

    /// The program with the one object that all the others belong to among what it shares, if it has
    /// one and rustc accepts that, and the object's class.
    fn rooted(&self, draft: &Draft) -> Option<(Draft, Checked, String)> {
        // Where the objects that there is one of share what they have, they are the root already.
        let has_root = self.large && !self.closed.lone.is_empty();
        if has_root || !draft.written.main.contains("struct World {") {
            return None;
        }
        let class = root::class_of(self.closed)?;
        let mut repairs = draft.repairs.clone();
        repairs.insert(Repair::Pool(class.clone()));
        self.say(|| format!("with {class} for what is shared"));
        match self.repaired(repairs, &HashSet::new(), 8, 0, &mut |_| Answer::No).ok()? {
            Repaired::Fine(draft, checked) => {
                let short = self.closed.classes[&class].short.clone();
                Some((draft, checked, short))
            }
            _ => None,
        }
    }

    /// The accepted program as it is written: without what it does not need, and with what works on
    /// what is shared as methods of that. A method called like one of `root`'s has another name.
    fn finished(
        &self,
        draft: Draft,
        checked: Checked,
        root: Option<&str>,
    ) -> Result<(String, Option<String>, Vec<Pool>), Refusal> {
        let pools = draft.written.pools.clone();
        let (main, support) = self.trimmed(draft, checked)?;
        let main = without_marks(&main);
        let alike: Step = &|main, support| Some((alike::merged(main)?, support));
        let quick: Step = &|main, support| hashes::quick(main, support.as_deref());
        let twins: Step = &|main, support| Some((twins::merged(main)?, support));
        let (main, support) = self.stepped(main, support, &[(&[alike, twins, quick], false)])?;
        passed_step("one function for those that are alike");
        let main = self.methods(main, &support, &pools, root)?;
        passed_step("methods");
        Ok((main, support, pools))
    }

    /// The accepted program with the functions that work on what it shares as methods of that, but
    /// for those that rustc has something against.
    fn methods(
        &self,
        main: String,
        support: &Option<String>,
        pools: &[Pool],
        root: Option<&str>,
    ) -> Result<String, Refusal> {
        let mut stay = HashSet::new();
        for _ in 0..12 {
            let Some((text, keys)) = methods::of_world(&main, pools, &stay, root) else { break };
            let written = Written { main: text, ..Written::default() };
            let draft = Draft { written, support: support.clone(), ..Draft::default() };
            let checked = self.checker.check(&[&draft], Of::Errors)?.pop().expect("one for the draft");
            if checked.errors.is_empty() {
                return Ok(methods::unmarked(&draft.written.main));
            }
            let text = &draft.written.main;
            let before = stay.len();
            for e in &checked.errors {
                self.say(|| format!("not a method: {}", e.rendered));
                let is_name = |c: char| c.is_alphanumeric() || c == '_';
                // The methods that the place calls, or else the one that it is in; and the other
                // places that rustc names if that has been tried.
                for &(start, end) in &e.spans {
                    let from = text[..start].rfind('\n').map_or(0, |n| n + 1);
                    let to = text[end..].find('\n').map_or(text.len(), |n| end + n);
                    let called = text[from..to].split(|c| !is_name(c)).filter_map(|w| keys.get(w));
                    let mut found: Vec<&String> = called.collect();
                    if found.is_empty() {
                        let within = text[..start].rfind("fn ").map(|n| &text[n + 3..]);
                        let name = within.and_then(|t| t.split(|c| !is_name(c)).next());
                        found.extend(name.and_then(|n| keys.get(n)));
                    }
                    let known = stay.len();
                    stay.extend(found.into_iter().cloned());
                    if stay.len() > known {
                        break;
                    }
                }
            }
            if stay.len() == before {
                break;
            }
        }
        Ok(methods::unmarked(&main))
    }

    /// The accepted program with its objects found by their ids, `world.units[id]`, if rustc agrees.
    fn indexed(
        &self,
        main: String,
        support: Option<String>,
        pools: &[Pool],
    ) -> Result<(String, Option<String>), Refusal> {
        let Some(mut by_id) = ids::indexed(&main, pools) else { return Ok((main, support)) };
        for _ in 0..3 {
            let written = Written { main: by_id.clone(), ..Written::default() };
            let draft = Draft { written, support: support.clone(), ..Draft::default() };
            let checked = self.checker.check(&[&draft], Of::Errors)?.pop().expect("one for the draft");
            if checked.errors.is_empty() {
                return Ok((by_id, support));
            }
            let fix = |start, end, text: &str| Fix { main: true, start, end, text: text.to_string() };
            let lent = checked.errors.iter().filter(|e| e.message.contains(LENT_INDEX));
            let lent: Vec<usize> = lent.filter_map(|e| Some(e.spans.first()?.0)).collect();
            let through = checked.errors.iter().map(|e| {
                let (start, end) = *e.spans.first()?;
                if e.message.contains(LENT_INDEX) {
                    return Some(match ids::own_name(&by_id, start..end, &lent) {
                        Some((name, first)) if first => vec![fix(name, name, "&")],
                        Some(_) => Vec::new(),
                        None => vec![fix(start, start, "*")],
                    });
                }
                if !by_id[..start].ends_with('.') {
                    return None;
                }
                // `id.0`, where an id is a number now.
                let gone = fix(start - 1, end, "");
                if e.message.starts_with(NO_PARTS) {
                    return Some(vec![gone]);
                }
                // `let id = lent.0;`
                let line = by_id[..start].rfind("let ")?;
                let value = line + by_id[line..].find(" = ")? + 3;
                let statement = &by_id[line..trim::end_of(&by_id, line)];
                let whole = statement.trim_end().len() == end + 1 - line;
                (whole && e.message.starts_with(LENT_PART)).then(|| vec![fix(value, value, "*"), gone])
            });
            let through: Option<Vec<Vec<Fix>>> = through.collect();
            let Some(through) = through else {
                self.say(|| format!("the ids find nothing: {}", checked.errors[0].rendered));
                break;
            };
            by_id = apply(&by_id, through.concat());
        }
        Ok((main, support))
    }

    /// The accepted program, with the changes that rustc proposes, and without what nothing uses.
    fn trimmed(&self, mut draft: Draft, mut checked: Checked) -> Result<(String, Option<String>), Refusal> {
        if let Some(whole) = draft.support.take() {
            let mut library = trim::Library::new(&whole);
            loop {
                draft.support = Some(library.text(&draft.written.main));
                let again = self.checker.check(&[&draft], Of::All)?.pop().expect("one for the draft");
                if again.errors.is_empty() {
                    checked = again;
                    break;
                }
                self.say(|| {
                    let first = |e: &Complaint| e.message.lines().next().unwrap_or("").to_string();
                    let errors: Vec<String> = again.errors.iter().map(first).collect();
                    format!("the support library needs more: {}", errors.join("; "))
                });
                if !library.restore(again.errors.iter().map(|e| e.says.as_str())) {
                    self.say(|| again.errors[0].rendered.clone());
                    draft.support = Some(whole);
                    break;
                }
            }
        }
        // Taking something out can leave more that nothing uses.
        for _ in 0..4 {
            if checked.fixes.is_empty() && checked.unused.is_empty() && checked.imports.is_empty() {
                break;
            }
            let less = |main: bool, text: &str| {
                let unused = checked.unused.iter().filter(|u| u.0 == main).flat_map(|u| {
                    let gone = trim::dead(text, u.1).into_iter();
                    gone.map(|(start, end)| Fix { main, start, end, text: String::new() })
                });
                let imports = checked.imports.iter().filter(|u| u.0 == main).map(|u| {
                    let (start, end) = trim::import(text, u.1, u.2);
                    Fix { main, start, end, text: String::new() }
                });
                let fixes = checked.fixes.iter().filter(|f| f.main == main).cloned();
                trim::without_empty(apply(text, fixes.chain(unused).chain(imports).collect()))
            };
            let main = less(true, &draft.written.main);
            let support = draft.support.as_deref().map(|s| less(false, s));
            let less = Draft { written: Written { main, ..Written::default() }, support, ..Draft::default() };
            let again = self.checker.check(&[&less], self.less())?.pop().expect("one for the draft");
            if !again.errors.is_empty() {
                self.say(|| format!("what is unused is not: {}", again.errors[0].rendered));
                break;
            }
            (draft, checked) = (less, again);
        }
        let support =
            draft.support.filter(|s| s.lines().any(|l| !l.trim().is_empty() && !l.starts_with("//")));
        Ok((draft.written.main, support))
    }
}

/// How the message starts for an index that is a loan of an id: `items.iter().filter(|it| world.items[it].x)`.
const LENT_INDEX: &str = "cannot be indexed by `&";

const NO_PARTS: &str = "`usize` is a primitive type";
const LENT_PART: &str = "no field `0` on type `&";

/// What a complaint of rustc is about, by the methods that the text it names comes from.
fn place(written: &Written, e: &Complaint) -> Place {
    let places = written_at(written, &marks(&written.main));
    let at = e.spans.first().map_or(0, |s| s.0);
    let methods = innermost(&places, at).map_or_else(Vec::new, |(_, methods)| methods.to_vec());
    let first = e.message.lines().next().unwrap_or_default();
    Place { text: e.rendered.clone(), what: format!("rustc: {first}"), methods, ..Place::default() }
}

/// What became of some methods: from where to where it goes in the text, and the methods.
type Part<'a> = (Range<usize>, &'a [MethodKey]);

/// The functions, and the parts of those that do for several methods.
fn written_at<'a>(written: &'a Written, marks: &[Mark]) -> Vec<Part<'a>> {
    let mut out = Vec::new();
    let mut open: Vec<Mark> = Vec::new();
    for mark in marks {
        let Some(Repair::Here(of)) = written.marks.get(mark.2) else { continue };
        match open.pop() {
            Some(start) if start.2 == mark.2 => out.push((start.1..mark.0, &**of)),
            last => open.extend(last.into_iter().chain([*mark])),
        }
    }
    out
}

/// The smallest of the parts that the place is in.
fn innermost<'a, 'b>(places: &'b [Part<'a>], at: usize) -> Option<&'b Part<'a>> {
    places.iter().filter(|(range, _)| range.contains(&at)).min_by_key(|(range, _)| range.len())
}

/// From here on another remedy is worth looking for.
const HEAVY: u32 = 5;

fn crate_name(entry: &str) -> String {
    let short = entry.rsplit('.').next().unwrap_or(entry);
    crate::generate::snake(short).trim_end_matches('_').to_string()
}

#[derive(Clone)]
struct Complaint {
    message: String,
    /// It is about who owns or lends a value, which another form of a place can settle.
    borrows: bool,
    /// Rust cannot tell what kind of number something is.
    vague: bool,
    /// Rust works out that an operation overflows, or divides by zero.
    overflow: bool,
    /// It does not keep rustc from looking at the rest of the program.
    whole: bool,
    rendered: String,
    /// All that it says, without what it quotes of the program and what it proposes.
    says: String,
    /// The places in the text that it names.
    spans: Vec<(usize, usize)>,
    /// The one of them that it is about.
    about: Option<(usize, usize)>,
}

/// A change to the text that rustc knows to be safe.
#[derive(Clone)]
struct Fix {
    /// Whether it is in `main.rs`, or in `support.rs`.
    main: bool,
    start: usize,
    end: usize,
    text: String,
}

/// What rustc says of a draft.
#[derive(Default)]
pub struct Checked {
    /// Rustc was only asked for errors, and for no more than that.
    some: bool,
    errors: Vec<Complaint>,
    fixes: Vec<Fix>,
    /// Where the names of the functions and types are that nothing uses, and in which file.
    unused: Vec<(bool, usize)>,
    /// The fields that nothing reads, after what they are in.
    unread: Vec<(String, String)>,
    /// The same for what is imported and not used.
    imports: Vec<(bool, usize, usize)>,
}

/// What rustc is asked about a draft.
#[derive(Clone, Copy, PartialEq)]
enum Of {
    /// Only what is wrong with it. In a large one that is only looked for in the functions that rustc
    /// does not know yet, or that name something that is another thing now.
    Errors,
    /// Also what it does not need.
    All,
    /// Also what only a build tells rustc; that takes twice as long.
    Build,
}

impl Checked {
    /// Notes which of the functions that rustc looked at it has nothing against.
    pub fn taught(&self, accepted: &mut Accepted, look: &Look) {
        let places = |e: &Complaint| e.about.iter().chain(&e.spans).map(|s| s.0).collect();
        let complaints: Vec<Vec<usize>> = self.errors.iter().map(places).collect();
        let whole = self.errors.iter().all(|e| e.whole);
        accepted.learn(look, whole.then_some(&complaints));
    }
}

struct Checker {
    directory: PathBuf,
    accepted: RefCell<Accepted>,
    /// Whether what rustc accepted once is left out where only errors are asked for.
    spares: Cell<bool>,
}

impl Checker {
    fn new(p: &Closed) -> Result<Checker, String> {
        let directory = std::env::temp_dir().join(format!("central-{}", std::process::id()));
        let named = |name: &String| format!("resources/{}", name.trim_start_matches('/'));
        let files: Vec<_> = p.resources.iter().map(|(name, text)| (named(name), text.clone())).collect();
        crate::write_files(&directory, &files).map_err(|e| format!("{}: {e}", directory.display()))?;
        Ok(Checker { directory, accepted: RefCell::default(), spares: Cell::new(true) })
    }

    /// Checks the drafts, all at the same time.
    fn check(&self, drafts: &[&Draft], of: Of) -> Result<Vec<Checked>, Refusal> {
        // Checks of the translator run the same texts by rustc again and again.
        let kept = std::env::var_os("CENTRAL_CHECKED").map(std::path::PathBuf::from);
        // What was read for the last steps is of no use for the next text.
        syntax::forget();
        passed_step("  a text for rustc");
        let mut runs = Vec::new();
        let if_built = [if of == Of::Build { "--emit=mir" } else { "--emit=metadata" }];
        for (i, draft) in drafts.iter().enumerate() {
            let (main, support) = (&draft.written.main, draft.support.as_deref().unwrap_or_default());
            let large = main.len() > known_bodies::LARGE;
            let some = large && of == Of::Errors;
            let built = of == Of::Build;
            let look = large.then(|| {
                let accepted = self.accepted.borrow();
                accepted.look(main, support, !some || !self.spares.get())
            });
            let less = look.as_ref().and_then(|l| Some((l.text.as_ref()?, main.len() - l.spared)));
            let whole = main.len();
            let (main, size) = less.unwrap_or((main, whole));
            if large {
                passed_step(&format!("    {} of {} KB of it", size / 1000, whole / 1000));
            }
            let kept = kept.as_ref().map(|d| d.join(key(main, support, built, some)));
            if let Some(report) = kept.as_ref().and_then(|k| std::fs::read_to_string(k).ok()) {
                runs.push((Err(report), look));
                continue;
            }
            let externs = crate::kinds::externs(&draft.written.main)?;
            let given = Given { main, support, externs, size, some };
            let run = self.run(i, given, drafts.len() == 1, &if_built)?;
            runs.push((Ok((run, kept)), look));
        }
        let mut out = Vec::new();
        for (run, look) in runs {
            let taught = |mut checked: Checked| {
                if let Some(look) = &look {
                    checked.taught(&mut self.accepted.borrow_mut(), look);
                    checked.some = of == Of::Errors;
                }
                checked
            };
            let (run, kept) = match run {
                Ok(run) => run,
                Err(report) => {
                    out.push(taught(read(&report)));
                    continue;
                }
            };
            let run = run.wait_with_output().map_err(|e| format!("rustc, which checks the program: {e}"))?;
            let report = String::from_utf8_lossy(&run.stderr);
            let mut checked = read(&report);
            // A full disk or memory says nothing about the text.
            if let Some(e) = checked
                .errors
                .iter()
                .find(|e| ["(os error 28)", "(os error 12)"].iter().any(|n| e.message.contains(n)))
            {
                return Err(Refusal::mistake(format!("rustc failed: {}", e.message)));
            }
            if drafts.len() == 1 && drafts[0].written.main.len() > WIDE {
                // Which thread is first is another matter each time.
                checked.errors.sort_by(|a, b| (&a.spans, &a.message).cmp(&(&b.spans, &b.message)));
            }
            if checked.errors.is_empty() && !run.status.success() {
                return Err(Refusal::mistake(format!(
                    "rustc failed: {}",
                    String::from_utf8_lossy(&run.stderr)
                )));
            }
            if let Some(kept) = kept {
                let part = kept.with_extension(std::process::id().to_string());
                let _ = std::fs::write(&part, &*report).and_then(|()| std::fs::rename(&part, &kept));
            }
            out.push(taught(checked));
        }
        let errors: Vec<String> = out.iter().map(|c| c.errors.len().to_string()).collect();
        passed_step(&format!("  {} errors from rustc", errors.join(", ")));
        Ok(out)
    }

    /// What rustc says of the values in the text that have another type than they should, with the types
    /// in full, by their places.
    fn types(&self, main: &str, support: &Option<String>) -> Result<Vec<(usize, String)>, Refusal> {
        let support = support.as_deref().unwrap_or_default();
        let spares = main.len() > known_bodies::LARGE && self.spares.get();
        let look = spares.then(|| self.accepted.borrow().look(main, support, false));
        let less = look.as_ref().and_then(|l| Some((l.text.as_deref()?, main.len() - l.spared)));
        let (text, size) = less.unwrap_or((main, main.len()));
        let given = Given { main: text, support, externs: crate::kinds::externs(main)?, size, some: spares };
        let run = self.run(0, given, true, &["--emit=metadata", "--diagnostic-width=5000"])?;
        let run = run.wait_with_output().map_err(|e| format!("rustc, which checks the program: {e}"))?;
        let checked = read(&String::from_utf8_lossy(&run.stderr));
        passed_step("  types from rustc");
        Ok(checked.errors.into_iter().filter_map(|e| Some((e.about?.0, e.says))).collect())
    }

    /// Has rustc look at a text in a directory of its own, `n`.
    fn run(&self, n: usize, given: Given, alone: bool, more: &[&str]) -> Result<Child, Refusal> {
        let Given { main, support, externs, size, some } = given;
        let directory = self.directory.join(n.to_string());
        let fail = |e: std::io::Error| format!("{}: {e}", directory.display());
        std::fs::create_dir_all(&directory).map_err(fail)?;
        std::fs::write(directory.join("main.rs"), main).map_err(fail)?;
        std::fs::write(directory.join("support.rs"), support).map_err(fail)?;
        let mut run = Command::new("rustc");
        if alone {
            with_threads(&mut run, size);
        }
        if some {
            run.args(["--cap-lints", "allow"]);
        }
        let run = run
            .args(externs)
            .args(["--edition", "2024", "--error-format=json"])
            .args(more)
            .args(["-C", "overflow-checks=off", "--out-dir"])
            .arg(&directory)
            .arg(directory.join("main.rs"))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("rustc, which checks the program: {e}"))?;
        Ok(run)
    }
}

/// A text for rustc to look at, with its support library.
struct Given<'a> {
    main: &'a str,
    support: &'a str,
    externs: Vec<String>,
    /// How much there is to look at.
    size: usize,
    /// It is not all of the program, and only errors matter.
    some: bool,
}

/// How large a program is that rustc has threads for.
const WIDE: usize = 500_000;

/// Has rustc look at a program of the size with several threads, if it is a large one.
pub(crate) fn with_threads(run: &mut Command, size: usize) {
    if size > WIDE {
        // That is not a part of rustc that is settled, but nothing but the check depends on it.
        run.env("RUSTC_BOOTSTRAP", "1").arg("-Zthreads=4");
    }
}

/// The name that what rustc says of a draft is kept under.
fn key(main: &str, support: &str, built: bool, some: bool) -> String {
    let hash = |seed: u8| {
        let mut h = std::hash::DefaultHasher::new();
        (seed, built, some, main, support).hash(&mut h);
        h.finish()
    };
    format!("{:016x}{:016x}", hash(0), hash(1))
}

/// Reads what rustc reports, one JSON object to a line.
pub fn read(report: &str) -> Checked {
    let mut out = Checked::default();
    for line in report.lines() {
        let Ok(d) = serde_json::from_str::<Value>(line) else { continue };
        let message = d["message"].as_str().unwrap_or_default().to_string();
        let code = d["code"]["code"].as_str().unwrap_or_default();
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let at = |s: &Value, k: &str| s[k].as_u64().unwrap_or(0) as usize;
        if d["level"] == "error" && !message.starts_with("aborting") {
            let mut spans = Vec::new();
            let vague = message.contains("{integer}")
                || message.contains("{float}")
                || message.starts_with("type annotations needed");
            collect(&d, vague, &mut spans);
            let about = list(&d["spans"]).iter().find(|s| s["is_primary"] == true).and_then(named_place);
            let borrows = matches!(code, "E0106" | "E0310" | "E0373" | "E0381" | "E0382" | "E0499")
                || code.starts_with("E05")
                || code.starts_with("E07");
            let mut says = message.clone();
            for part in std::iter::once(&d).chain(d["children"].as_array().into_iter().flatten()) {
                let text = part["message"].as_str().unwrap_or_default();
                if !text.starts_with("the following other types") {
                    says.push_str(&format!("\n{text}"));
                }
                for s in list(&part["spans"]) {
                    says.push_str(&format!("\n{}", s["label"].as_str().unwrap_or_default()));
                }
            }
            let rendered = d["rendered"].as_str().unwrap_or_default().to_string();
            let overflow = matches!(code, "arithmetic_overflow" | "unconditional_panic" | "E0080");
            // What cannot be read has no number, and neither have some that are found last.
            let last = ["lifetime may not", "captured variable cannot", "implementation of"];
            let whole = !code.is_empty() || last.iter().any(|l| message.starts_with(l));
            let complaint =
                Complaint { message, borrows, vague, overflow, whole, rendered, says, spans, about };
            out.errors.push(complaint);
        } else if code == "unused_imports" {
            for s in list(&d["spans"]).iter().filter(|s| s["is_primary"] == true) {
                let (start, end) = (at(s, "byte_start"), at(s, "byte_end"));
                out.imports.push((in_main(s), start, end));
            }
        } else if matches!(code, "unused_mut" | "unused_parens" | "unused_braces") {
            for child in list(&d["children"]) {
                for s in list(&child["spans"]) {
                    if s["suggestion_applicability"] == "MachineApplicable" {
                        out.fixes.push(Fix {
                            main: in_main(&s),
                            start: at(&s, "byte_start"),
                            end: at(&s, "byte_end"),
                            text: s["suggested_replacement"].as_str().unwrap_or_default().to_string(),
                        });
                    }
                }
            }
        } else if code == "unreachable_patterns" {
            // The arm for what cannot be, where the arms before it leave nothing.
            for s in list(&d["spans"]).iter().filter(|s| s["is_primary"] == true) {
                if s["text"][0]["text"].as_str().is_some_and(|t| t.trim() == "_ => unreachable!(),") {
                    let start = at(s, "byte_start");
                    let end = start + "_ => unreachable!(),".len();
                    out.fixes.push(Fix { main: in_main(s), start, end, text: String::new() });
                }
            }
        } else if code == "dead_code" && message.contains("never read") {
            let spans = list(&d["spans"]);
            let named = |s: &Value| {
                let line: Vec<char> = s["text"][0]["text"].as_str().unwrap_or_default().chars().collect();
                let (from, to) = (at(s, "column_start").max(1) - 1, at(s, "column_end").max(1) - 1);
                line.get(from..to).map(|name| name.iter().collect::<String>()).unwrap_or_default()
            };
            let (fields, holder): (Vec<&Value>, Vec<&Value>) =
                spans.iter().partition(|s| s["is_primary"] == true);
            for h in holder.iter().filter(|s| in_main(s)) {
                out.unread.extend(fields.iter().map(|f| (named(h), named(f))));
            }
        } else if code == "dead_code"
            && (message.contains("never used") || message.contains("is never constructed"))
            && !message.starts_with("variant")
        {
            let named = list(&d["spans"]);
            let named = named.iter().filter(|s| s["is_primary"] == true);
            out.unused.extend(named.map(|s| (in_main(s), at(s, "byte_start"))));
        }
    }
    out
}

impl Drop for Checker {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn in_main(span: &Value) -> bool {
    span["file_name"].as_str().is_some_and(|f| f.ends_with("main.rs"))
}

/// The place in the program, also for what a macro wrote.
fn named_place(s: &Value) -> Option<(usize, usize)> {
    let mut s = s;
    while !in_main(s) && s["expansion"]["span"].is_object() {
        s = &s["expansion"]["span"];
    }
    let at = |k: &str| s[k].as_u64().unwrap_or(0) as usize;
    in_main(s).then(|| (at("byte_start"), at("byte_end")))
}

/// The places that a message names; with `help`, those of its advice, too.
fn collect(d: &Value, help: bool, out: &mut Vec<(usize, usize)>) {
    for s in d["spans"].as_array().into_iter().flatten() {
        out.extend(named_place(s));
    }
    for c in d["children"].as_array().into_iter().flatten() {
        if help || c["level"] != "help" {
            collect(c, help, out);
        }
    }
}

/// Whether the form puts something in a pool: the family if that is one of objects.
fn shares(r: &Repair) -> Option<Option<&str>> {
    match r {
        Repair::Pool(family) => Some(Some(family)),
        Repair::PoolNode(_) => Some(None),
        _ => None,
    }
}

/// What the forms that share objects through a pool cost, at the least.
const POOL: u32 = 7;

/// Whether there is another way to write the program as the containers of some kinds are in a pool: what
/// a pool lends is lent in one way.
fn tied(repairs: &HashSet<Repair>, instead: &mut dyn FnMut(Ask) -> Answer) -> bool {
    let nodes =
        repairs.iter().filter_map(|r| if let Repair::PoolNode(node) = r { Some(*node) } else { None });
    let mut other = false;
    for node in nodes {
        other |= instead(Ask::Arrays(node)) == Answer::Yes;
    }
    other
}

/// Whether there is another way to write the program as some repairs put objects in a pool, given the
/// methods that rustc complains about.
fn pooled<'a>(
    repairs: impl Iterator<Item = &'a Repair>,
    blamed: &[&MethodKey],
    instead: &mut dyn FnMut(Ask) -> Answer,
) -> bool {
    // In the same order each time.
    let families: BTreeSet<Option<&str>> = repairs.filter_map(shares).collect();
    families.into_iter().any(|family| instead(Ask::Pool(family, blamed)) == Answer::Yes)
}

/// Whether the form is about what the program shares, or what it is made of: it is known again where
/// the program is written once more from the start.
fn stays(r: &Repair) -> bool {
    cost(r) >= POOL || matches!(r, Repair::Wrap(_) | Repair::Parts(_) | Repair::Level(..))
}

/// How much a form costs the program: the least comes first.
fn cost(r: &Repair) -> u32 {
    match r {
        Repair::Start(..) | Repair::Typed(..) | Repair::Wrap(_) | Repair::Here(_) => 0,
        Repair::Lend(..) | Repair::Unnamed(..) | Repair::Keep(_) => 1,
        Repair::Clone(_) | Repair::Changing(_) => 1,
        Repair::Lift(_) | Repair::ByIndex(_) | Repair::Loop(_) | Repair::Level(..) | Repair::Parts(_) => 2,
        Repair::Own(..) | Repair::Take(..) => 3,
        Repair::Return(_) | Repair::Place(..) => 4,
        Repair::Reload(_) | Repair::Held(..) => 5,
        Repair::PoolNode(_) => 7,
        Repair::Several(_) => 3,
        Repair::Pool(_) => 8,
    }
}

/// A mark in the text: where it starts and ends, the number of its decision, and whether that
/// only answers complaints about just what follows it.
type Mark = (usize, usize, usize, bool);

fn marks(text: &str) -> Vec<Mark> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find("/*~") {
        let start = from + i;
        let Some(len) = text[start..].find("~*/") else { break };
        let number = &text[start + 3..start + len];
        let exact = number.ends_with('!');
        if let Ok(n) = number.trim_end_matches('!').parse() {
            out.push((start, start + len + 3, n, exact));
        }
        from = start + len + 3;
    }
    out
}

/// The decision to move for a complaint: of those marked right at the places it names, the one
/// whose next form costs least; else one in the same function.
fn remedy(
    written: &Written,
    marks: &[Mark],
    places: &[Part],
    e: &Complaint,
    done: &HashSet<Repair>,
    banned: &HashSet<Repair>,
) -> Option<Repair> {
    let text = &written.main;
    let new = |n: usize| {
        let open = |r: &&Repair| !matches!(r, Repair::Here(_)) && !done.contains(*r) && !banned.contains(*r);
        written.marks.get(n).filter(open)
    };
    // What is wrong in a chain of iterators can be right in the loop.
    for (i, (from, _, n, _)) in marks.iter().enumerate() {
        if let Some(r @ Repair::Loop(_)) = new(*n)
            && let Some((_, to, ..)) = marks[i + 1..].iter().find(|m| m.2 == *n)
            && e.spans.iter().any(|(start, end)| start < to && end > from)
        {
            return Some(r.clone());
        }
    }
    if e.vague
        && let Some(r) = declared(text, e, marks, &new)
    {
        return Some(r.clone());
    }
    // `let big = 4 * 3_000_000_000;`, which nothing says the kind of.
    if e.message.starts_with("literal out of range") {
        let start = e.spans.first()?.0;
        let before = marks.iter().rev().filter(|m| m.1 <= start && !text[m.1..start].contains(";\n"));
        return before.filter_map(|m| new(m.2)).find(|r| matches!(r, Repair::Typed(..))).cloned();
    }
    if e.overflow {
        let all = Repair::Wrap(0);
        return if done.contains(&all) { operation(text, e, marks, &new).cloned() } else { Some(all) };
    }
    // Its own complaint names the closure, and no other one is about that.
    if ["captured variable in a `Fn` closure", "closure that implements the `Fn` trait"]
        .iter()
        .any(|said| e.message.contains(said))
    {
        let bare = |from: usize, to: usize| {
            from <= to && text[from..to].split_inclusive("*/").all(|m| m.starts_with("/*~"))
        };
        let closures = marks.iter().filter(|m| e.spans.iter().any(|(start, _)| bare(m.1, *start)));
        if let Some(r) = closures.filter_map(|m| new(m.2)).find(|r| matches!(r, Repair::Changing(_))) {
            return Some(r.clone());
        }
    }
    let mut found: Vec<&Repair> = Vec::new();
    for (start, end) in &e.spans {
        for (from, to, n, exact) in marks {
            if *exact && to != start {
                continue;
            }
            let before = to <= start && start - to <= 40 && {
                let between = &text[*to..*start];
                // Only what the marked expression starts with, or the name that a `let` gives it.
                between.chars().all(|c| "&*( ".contains(c))
                    || between.trim_start() == "let "
                    || between.trim_start() == "let mut "
                    || {
                        let bare = between.trim_start_matches(['&', '*', '(']);
                        bare.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
                    }
            };
            let inside = from >= start && to <= end;
            if (before || inside)
                && let Some(r) = new(*n).filter(|r| !matches!(r, Repair::Wrap(_) | Repair::Changing(_)))
            {
                found.push(r);
            }
        }
    }
    // What a type says does not make a loan last.
    if e.borrows {
        found.retain(|r| !matches!(r, Repair::Typed(..)));
    }
    // `let row = name.and_then(|it| world.rows.get(it)).unwrap();`: the loan starts within what the
    // local gets, which can be a copy of its own.
    if found.is_empty() && e.borrows {
        let gets = |start: usize| {
            let line = text[..start].rfind('\n').map_or(0, |n| n + 1);
            let mark = marks.iter().find(|m| m.0 >= line && m.1 <= start)?;
            let named = text[line..mark.0].trim().strip_prefix("let ")?.strip_suffix(" =")?;
            let whole = !text[mark.1..start].contains(';');
            new(mark.2).filter(|r| {
                whole && matches!(r, Repair::Own(_, own) if own == named.trim_start_matches("mut "))
            })
        };
        found = e.spans.iter().filter_map(|s| gets(s.0)).collect();
    }
    // A loan that what is called gives back can start at what the call is given.
    if found.is_empty() && e.borrows {
        let given = |m: &&Mark| !m.3 && e.spans.iter().any(|(start, _)| is_argument(text, m.1, *start));
        let some = marks.iter().filter(given).filter_map(|m| new(m.2));
        found =
            some.filter(|r| matches!(r, Repair::Own(..) | Repair::Return(_) | Repair::Clone(_))).collect();
    }
    // An object that several places have, and that cannot be copied for them.
    if found.is_empty()
        && let Some(r) = shared_by(written, e).filter(|r| !done.contains(r) && !banned.contains(r))
    {
        return Some(r);
    }
    if found.is_empty() && e.borrows {
        let start = e.spans.first()?.0;
        let part = innermost(places, start).map(|(range, _)| (range.start, range.end));
        let (from, to) = part.unwrap_or_else(|| function_around(text, start));
        let within = |from: usize, to: usize| -> Vec<&Repair> {
            let some = marks.iter().filter(|m| m.0 >= from && m.0 < to && !m.3).filter_map(|m| new(m.2));
            some.filter(|r| !matches!(r, Repair::Wrap(_) | Repair::Typed(..) | Repair::Changing(_))).collect()
        };
        // Rather in the statement itself, which is a line.
        let line = text[..start].rfind('\n').map_or(0, |n| n + 1);
        found = within(line.max(from), text[start..].find('\n').map_or(to, |n| (start + n).min(to)));
        if found.is_empty() {
            found = within(from, to);
        }
    }
    // Of the fields that a match lends, the one that is used where the loan cannot last.
    let used = |r: &Repair| matches!(r, Repair::Level(_, f) if e.spans.iter().any(|(a, b)| text[*a..*b].trim_start_matches('*') == f));
    found.into_iter().min_by_key(|r| (cost(r), !used(r))).cloned()
}

/// The other arguments of a call that cannot be loans of the world where `r` says that one cannot:
/// rustc only names the first of those that a later argument ends.
fn lent_with(written: &Written, marks: &[Mark], e: &Complaint, r: &Repair) -> Vec<Repair> {
    let text = &written.main;
    let (Some(ends), true) = (e.spans.first(), e.borrows) else { return Vec::new() };
    let loan = marks.iter().position(|m| {
        written.marks.get(m.2) == Some(r)
            && m.1 < ends.0
            && e.spans.iter().any(|s| s.0 >= m.1 && s.0 - m.1 <= LOAN.len())
    });
    let Some(loan) = loan else { return Vec::new() };
    let (mut out, mut depth, mut at) = (Vec::new(), 0, marks[loan].1);
    for m in marks[loan + 1..].iter().take_while(|m| m.0 < ends.0) {
        for c in text[at..m.0].bytes() {
            match c {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                b';' if depth == 0 => return out,
                _ => {}
            }
            if depth < 0 {
                return out;
            }
        }
        at = m.1;
        if depth == 0
            && text[m.1..].starts_with(LOAN)
            && let Some(other @ Repair::Clone(_)) = written.marks.get(m.2)
        {
            out.push(other.clone());
        }
    }
    out
}

/// How a loan of something in the world starts.
const LOAN: &str = "&world.";

/// The operation that a complaint names: the one marked where the place starts and where it ends.
fn operation<'a>(
    text: &str,
    e: &Complaint,
    marks: &[Mark],
    new: &dyn Fn(usize) -> Option<&'a Repair>,
) -> Option<&'a Repair> {
    // What stands between a mark and the place: parentheses, and the marks of other operations.
    let near = |from: usize, to: usize| {
        let mut rest = text[from.min(to)..from.max(to)].trim_start_matches(['(', ')', ' ']);
        while let Some(next) = rest.strip_prefix("/*~").and_then(|r| r.split_once("~*/")) {
            rest = next.1.trim_start_matches(['(', ')', ' ']);
        }
        rest.is_empty()
    };
    e.spans.iter().find_map(|&(start, end)| {
        let starts = |m: &&Mark| near(m.1, start);
        let ends = |n: usize| marks.iter().any(|m| m.2 == n && near(end, m.0));
        let mut found = marks.iter().filter(starts).filter(|m| ends(m.2));
        let wraps = |m: &Mark| new(m.2).filter(|r| matches!(r, Repair::Wrap(_)));
        // `state[0] = FIRST + SECOND;`: of what goes to an element, the whole assignment is named. The
        // first mark within is that of the last operation.
        found.find_map(wraps).or_else(|| {
            let assigned = text[start..end].split_once(" = ")?.0.len() + start;
            marks.iter().filter(|m| m.0 >= assigned && m.1 <= end).find_map(wraps)
        })
    })
}

/// The declaration behind a number whose kind Rust cannot tell: the one that rustc points at, else
/// the list that the line of the complaint reads, else the nearest list before it.
fn declared<'a>(
    text: &str,
    e: &Complaint,
    marks: &[Mark],
    new: &dyn Fn(usize) -> Option<&'a Repair>,
) -> Option<&'a Repair> {
    let start = e.spans.first()?.0;
    let (from, _) = function_around(text, start);
    let line = &text[text[..start].rfind('\n').map_or(0, |i| i + 1)..start];
    let mut lists = Vec::new();
    for (_, to, n, _) in marks.iter().filter(|m| m.0 >= from && m.0 < start) {
        let Some(r @ Repair::Typed(..)) = new(*n) else { continue };
        let rest = &text[*to..];
        let head = rest.trim_start_matches("let ").trim_start_matches("mut ");
        let length = head.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(head.len());
        // Its name, or what makes its value.
        let end = to + (rest.len() - head.len()) + head.find('\n').unwrap_or(length).max(length);
        if e.spans.iter().any(|(s, _)| (*to..=end).contains(s)) {
            return Some(r);
        }
        let first = head[length..].lines().next().unwrap_or_default();
        if first.starts_with(" = vec![") || first.contains("::new()") || first.contains("None") {
            lists.push((&head[..length], r));
        }
    }
    let named = |name: &str| line.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == name);
    lists.iter().rev().find(|(name, _)| named(name)).or(lists.last()).map(|(_, r)| *r)
}

/// The pool for the objects of a struct that would have to be copied, but cannot be.
fn shared_by(written: &Written, e: &Complaint) -> Option<Repair> {
    let named = |before: &str, after: &str| {
        let (_, rest) = e.says.split_once(before)?;
        let (name, rest) = rest.split_once('`')?;
        rest.starts_with(after).then_some(name)
    };
    let name = named("no method named `clone` found for struct `", " in")
        .or_else(|| named("if `", " implemented `Clone`"))?;
    Some(Repair::Pool(written.single.get(name)?.clone()))
}

/// Whether a call starts at `from`, behind other marks at most, that has an argument at `at`.
fn is_argument(text: &str, from: usize, at: usize) -> bool {
    if from >= at || at - from > 400 {
        return false;
    }
    let mut call = &text[from..at];
    while let Some((_, rest)) = call.strip_prefix("/*~").and_then(|c| c.split_once("~*/")) {
        call = rest;
    }
    let name = call.find(|c: char| !c.is_alphanumeric() && !"_.:".contains(c)).unwrap_or(call.len());
    let mut depth = 0;
    name > 0
        && call[name..].starts_with('(')
        && call[name..].bytes().enumerate().all(|(i, c)| {
            match c {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth -= 1,
                _ => {}
            }
            depth > 0 || i == 0
        })
        && depth == 1
}

/// The numbers of the marks in a line.
fn marks_in(line: &str) -> Vec<usize> {
    let after = line.split("/*~").skip(1);
    after.filter_map(|m| m.split_once("~*/")?.0.trim_end_matches('!').parse().ok()).collect()
}

fn function_around(text: &str, at: usize) -> (usize, usize) {
    let start = text[..at].rfind("\nfn ").map_or(0, |i| i + 1);
    let end = text[at..].find("\nfn ").map_or(text.len(), |i| at + i);
    (start, end)
}

fn apply(text: &str, mut fixes: Vec<Fix>) -> String {
    // What is inside of something that goes, goes with it.
    let gone: Vec<(usize, usize)> =
        fixes.iter().filter(|f| f.text.is_empty()).map(|f| (f.start, f.end)).collect();
    fixes.retain(|f| !gone.iter().any(|g| g.0 <= f.start && f.end <= g.1 && g.1 - g.0 > f.end - f.start));
    fixes.sort_by_key(|f| std::cmp::Reverse((f.start, f.end)));
    let mut out = text.to_string();
    let mut limit = usize::MAX;
    for f in fixes {
        if f.end <= limit && f.end <= out.len() {
            out.replace_range(f.start..f.end, &f.text);
            limit = f.start;
        }
    }
    out
}

pub fn without_marks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, end, ..) in marks(text) {
        out.push_str(&text[at..start]);
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// What constants are called where another one has the name, and that name.
fn longer(p: &Closed) -> Vec<(String, String)> {
    let names = p.statics.iter().filter_map(|s| {
        let name = crate::generate::snake(&s.name).to_uppercase();
        let class = crate::generate::snake(&p.classes.get(&s.class)?.short).to_uppercase();
        Some((format!("{name}_{class}"), name))
    });
    names.collect()
}

/// The text as rustfmt lays it out, or as it is where rustfmt is not there.
pub fn format(text: &str) -> String {
    let mut text = formatted(text);
    // What stood in a line that is too long can have others in it that are.
    for _ in 0..3 {
        let Some(open) = opened(&text).or_else(|| lifted(&text)) else { break };
        text = formatted(&open);
    }
    if let Some((short, long)) = shortened(&text) {
        text = with_long(&formatted(&short), &long).unwrap_or(text);
    }
    crate::tightened(&text)
}

/// The text with a shorter one in place of each text in quotes that is too long for any line, and
/// these: rustfmt leaves the statements that have one as they are.
fn shortened(text: &str) -> Option<(String, Vec<&str>)> {
    let (mut out, mut long) = (String::new(), Vec::new());
    for line in text.split_inclusive('\n') {
        let mut left = line;
        if line.trim_end().chars().count() > WIDTH && !line.trim_start().starts_with("//") {
            while let Some((from, to)) = quoted(left) {
                let said = &left[from..to];
                out.push_str(&left[..from]);
                if said.chars().count() > LONG {
                    out.push_str(&stand_in(long.len()));
                    long.push(said);
                } else {
                    out.push_str(said);
                }
                left = &left[to..];
            }
        }
        out.push_str(left);
    }
    (!long.is_empty()).then_some((out, long))
}

/// What stands for a long text while rustfmt lays the code out. It wants a line of its own, too.
fn stand_in(i: usize) -> String {
    format!("\"{:_<LONG$}\"", format!("text_{i}_"))
}

fn with_long(text: &str, long: &[&str]) -> Option<String> {
    let mut out = String::new();
    let mut left = text;
    for (i, said) in long.iter().enumerate() {
        let (before, after) = left.split_once(&stand_in(i))?;
        out.push_str(before);
        out.push_str(said);
        left = after;
    }
    out.push_str(left);
    Some(out)
}

/// The text with each test for a pattern and more, `matches!(x, P if y)`, on several lines where it is
/// in a line that is too long: rustfmt leaves these as they are, and all of the function with them.
fn opened(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut done = 0;
    for (at, line) in lines(text) {
        let Some(from) = line.find("matches!(").filter(|_| line.chars().count() > WIDTH) else { continue };
        let from = at + from + "matches!".len();
        let Some(end) = closing(&text[from..]).map(|n| from + n) else { continue };
        let said = &text[from + 1..end];
        if from < done || said.contains('\n') {
            continue;
        }
        let Some(comma) = said.find(", ") else { continue };
        let (of, pattern) = (&said[..comma], &said[comma + 2..]);
        let Some((kind, test)) = pattern.split_once(" if ") else { continue };
        let between = if kind.len() + test.len() > SHORT { "\n        if " } else { " if " };
        out.push_str(&text[done..from]);
        out.push_str(&format!("(\n    {of},\n    {kind}{between}{test}\n)"));
        done = end + 1;
    }
    out.push_str(&text[done..]);
    (done > 0).then_some(out)
}

/// The text in which a long text in quotes that is one of several things in a line has a name of its
/// own before that: `let number = r"^((-\s*)?[0-9]+..";`. rustfmt leaves the whole line as it is, too.
fn lifted(text: &str) -> Option<String> {
    let lines: Vec<(usize, &str)> = lines(text).collect();
    let mut out = String::new();
    let mut done = 0;
    for (i, &(at, line)) in lines.iter().enumerate() {
        // It is a statement of its own.
        let before = lines[..i].last().map_or("", |l| l.1.trim_end());
        if line.trim_end().len() <= WIDTH
            || line.trim_end().ends_with(',')
            || !before.ends_with([';', '{', '}'])
            || before.trim_start().starts_with("match ")
        {
            continue;
        }
        let mut names: Vec<String> = Vec::new();
        let (mut lets, mut rest, mut left) = (String::new(), String::new(), line);
        let bare = line.trim_start().len();
        let indent = &line[..line.len() - bare];
        while let Some((from, to)) = quoted(left) {
            let (head, said) = (&left[..from], &left[from..to]);
            let name = field_before(head).filter(|_| said.len() > SHORT && bare > said.len() + SHORT);
            let name =
                name.filter(|n| !names.contains(n) && !crate::generate::mentions(text, &format!("let {n}")));
            rest.push_str(head);
            match name {
                Some(name) => {
                    lets.push_str(&format!("{indent}let {name} = {said};\n"));
                    rest.push_str(&name);
                    names.push(name);
                }
                None => rest.push_str(said),
            }
            left = &left[to..];
        }
        if !names.is_empty() {
            out.push_str(&text[done..at]);
            out.push_str(&lets);
            out.push_str(&rest);
            out.push_str(left);
            done = at + line.len();
        }
    }
    out.push_str(&text[done..]);
    (done > 0).then_some(out)
}

/// The field of an object that the code ends in the value of.
fn field_before(code: &str) -> Option<String> {
    // What a macro is to write has to stand in it.
    if code.ends_with("!(") {
        return None;
    }
    let (before, _) = code.rsplit_once(": ")?;
    let name: String = before.chars().rev().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    let name: String = name.chars().rev().collect();
    let lead = before.strip_suffix(name.as_str())?;
    (name.starts_with(|c: char| c.is_ascii_lowercase()) && lead.ends_with([' ', '{'])).then_some(name)
}

/// How long a line can be, and how long a pattern and its test can be in one.
const WIDTH: usize = 100;
const SHORT: usize = 70;
/// How long a text in quotes can be to fit in a line with something around it.
const LONG: usize = 80;

fn formatted(text: &str) -> String {
    use std::io::Write;
    let run = Command::new("rustfmt")
        .args(crate::STYLE)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = run else { return text.to_string() };
    let sent = child.stdin.take().is_some_and(|mut i| i.write_all(text.as_bytes()).is_ok());
    match child.wait_with_output() {
        Ok(out) if sent && out.status.success() => {
            String::from_utf8(out.stdout).unwrap_or_else(|_| text.to_string())
        }
        _ => text.to_string(),
    }
}

/// Where the first text in quotes begins and ends in the code.
fn quoted(code: &str) -> Option<(usize, usize)> {
    let bytes = code.as_bytes();
    let mut at = 0;
    while let Some(&c) = bytes.get(at) {
        match c {
            b'"' => {
                let mut end = at + 1;
                while *bytes.get(end)? != b'"' {
                    end += if bytes[end] == b'\\' { 2 } else { 1 };
                }
                return Some((at, end + 1));
            }
            b'r' if raw(code, at).is_some() => return raw(code, at).map(|end| (at, end + 1)),
            b'\'' if bytes.get(at + 1) == Some(&b'\\') => at += 3,
            b'\'' if bytes.get(at + 2) == Some(&b'\'') => at += 2,
            _ => {}
        }
        at += 1;
    }
    None
}

/// Where the text without escapes ends that begins at the place, if one does.
fn raw(text: &str, at: usize) -> Option<usize> {
    let before = text[..at].chars().next_back();
    if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let rest = &text[at + 1..];
    let marks = rest.len() - rest.trim_start_matches('#').len();
    let said = rest[marks..].strip_prefix('"')?;
    let end = format!("\"{}", "#".repeat(marks));
    said.find(&end).map(|n| at + 1 + marks + 1 + n + end.len() - 1)
}

/// The lines of the text, and where each begins.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    text.split_inclusive('\n').map(move |line| {
        at += line.len();
        (at - line.len(), line.trim_end())
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_test_for_a_pattern_and_more_is_written_on_several_lines() {
        let text = "impl W {\n    fn count(&self) -> usize {\n        self.lives[self.holder.live].iter().filter(|&&entity| matches!(&self.entities[entity].kind, Kind::Tower(tower) if tower.placed_side == self.enemy)).count()\n    }\n}\n";
        let good = "impl W {\n    fn count(&self) -> usize {\n        self.lives[self.holder.live]\n            .iter()\n            .filter(|&&entity| {\n                matches!(\n                    &self.entities[entity].kind,\n                    Kind::Tower(tower) if tower.placed_side == self.enemy\n                )\n            })\n            .count()\n    }\n}\n";
        assert_eq!(super::format(text), good);
        assert_eq!(super::format(good), good);
    }

    #[test]
    fn a_long_text_among_other_things_has_a_name() {
        let number = r#"r"^((-\s*)?[0-9]+(\.[0-9]+)?([eE]-?[0-9]+(\.[0-9]+)?)?|0x[0-9a-fA-F]+|0b[01]+|0o[0-7]+|NaN|Infinity)\b""#;
        let text = format!(
            "fn words() -> Words {{\n    Words {{ number: Regex::new({number}).unwrap(), comment: Regex::new(r\"^#.*\").unwrap(), depth: 0 }}\n}}\n"
        );
        let good = format!(
            "fn words() -> Words {{\n    let number = {number};\n    Words {{ number: Regex::new(number).unwrap(), comment: Regex::new(r\"^#.*\").unwrap(), depth: 0 }}\n}}\n"
        );
        assert_eq!(super::format(&text), good);
        assert_eq!(super::format(&good), good);
        let text = format!(
            "fn words(x: &str) -> Words {{\n    Words {{ number: Regex::new(&format!({number}, x)).unwrap(), depth: 0 }}\n}}\n"
        );
        assert!(!super::format(&text).contains("let number"));
    }

    #[test]
    fn what_is_around_a_long_text_has_its_lines() {
        let long = format!("r\"{}\\d\"", "word|".repeat(30));
        let text = format!(
            "fn words() -> Words {{\nWords {{ depth: 0,\nall: vec![[Some(Regex::new({long}).unwrap()), None], [None, None]], names: Vec::new() }}\n}}\n"
        );
        let good = format!(
            "fn words() -> Words {{\n    Words {{\n        depth: 0,\n        all: vec![\n            [\n                Some(\n                    Regex::new(\n                        {long},\n                    )\n                    .unwrap(),\n                ),\n                None,\n            ],\n            [None, None],\n        ],\n        names: Vec::new(),\n    }}\n}}\n"
        );
        assert_eq!(super::format(&text), good);
        assert_eq!(super::format(&good), good);
    }
}
