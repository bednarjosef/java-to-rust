//! The central layer. A front end says what a program means, in Core ([`ir`]); this crate finds the
//! leanest Rust that means the same. It knows nothing of the language the program was written in.
//!
//! 1. [`specialize`] closes the program over what can run and makes its generics concrete.
//! 2. [`infer`] finds what each value can be.
//!    [`unions`] gives the places that hold values of unlike kinds a family of their own.
//!    [`passed`] drops the parameters that say nothing new.
//!    [`layout`] finds better homes for some of what the program keeps.
//! 3. [`plan`] chooses how each class and container is held.
//! 4. [`gen`](generate) writes Rust by the plan, and moves decisions that cannot hold.
//! 5. [`oracle`] has rustc check the result: what its borrow checker refuses is moved, too.
//!    Where objects would have to go to a pool, [`other`] first looks for another way to write the
//!    program: [`handed`] names an object by where it went, and [`elements`] by its position in a
//!    list. Then steps 3 to 5 begin again.

mod afresh;
mod again;
mod ahead;
mod aliases;
mod alone;
mod always;
mod among;
mod any_kind;
mod apart;
mod around;
mod asked;
mod begun;
mod belongs;
mod bodies;
mod borrowed;
mod bounds;
mod bridges;
mod builders;
mod built;
mod byte_places;
mod cached;
mod carried;
mod causes;
mod characters;
mod chosen;
mod collections;
mod collectors;
mod common;
mod constants;
mod construct;
mod copies;
mod counts;
mod delegated;
mod digests;
mod dissolve;
mod distances;
mod drained;
mod dressed;
mod early;
mod elements;
mod endings;
mod ends;
mod entire;
mod entries;
mod enums;
mod erased;
mod even;
mod facts;
mod failures;
mod files;
mod fill;
mod filled;
mod flags;
mod floors;
mod forks;
mod formats;
mod found;
mod functional;
mod futures;
mod gathered;
mod generate;
mod given;
mod grown;
mod guards;
mod handed;
mod heads;
mod held;
mod infer;
mod instead;
pub mod ir;
mod iterators;
mod its_own;
pub mod java;
mod joined;
mod keepers;
mod kept;
mod keyed;
mod kinds;
mod laid;
mod lasts;
mod later;
mod latest;
mod layout;
pub mod left;
mod lent;
mod lent_texts;
mod lettered;
mod letters;
mod listed;
mod locks;
mod loose;
mod low_bits;
mod made;
mod markers;
mod matchers;
mod merged;
mod missing;
mod narrower;
mod nexts;
mod nobody;
mod octets;
mod once;
mod one_kind;
mod only;
mod opened;
mod oracle;
mod ordered;
mod other;
mod outset;
mod paired;
mod parts;
mod passed;
mod patterns;
mod peeked;
mod phantom;
mod plan;
mod pointers;
mod polish;
mod positions;
mod printing;
mod ranges;
mod remembered;
mod renewed;
mod rest;
mod said;
mod same;
mod selfsame;
mod sentinels;
mod settings;
mod settled;
mod shadowed;
mod shifted;
mod shortcuts;
mod simplify;
mod sorters;
mod specialize;
mod spelled;
mod spent;
mod spread;
mod stand_ins;
mod stateless;
mod still;
mod stores;
mod stretches;
mod subjects;
mod sunk;
mod support;
mod tested;
mod texts;
mod there;
mod thread_names;
mod threads;
mod thrown;
mod tidy;
mod titles;
mod tokens;
mod touches;
mod trim;
mod truths;
mod turned;
mod twice;
mod unchanged;
mod unheard;
mod unions;
mod unrelated;
mod until;
mod usually;
mod views;
mod visit;
mod waits;
mod walked;
mod walks;
mod whole;
mod why;
mod widened;
mod wider;
mod worded;
mod wrappers;
mod young;

use crate::plan::Repair;
use hashbrown::HashSet;
use left::Place;
use oracle::{Answer, Ask};
use serde::Deserialize;
use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Instant;

#[derive(Default, Clone)]
pub struct Options {
    /// Say on standard error what was decided and why.
    pub explain: bool,
    /// Do not ask rustc: the output may not compile.
    pub unchecked: bool,
    /// Keep all of a large program in one file.
    pub one_file: bool,
    /// Refuse a program that has something without a counterpart, instead of leaving a `todo!`.
    pub strict: bool,
}

/// Why there is no translation.
#[derive(Debug)]
pub enum Refusal {
    /// The places of the program that stand in the way, in order.
    Program(Vec<Place>),
    /// The translator itself fails, at these places if it is known; the program is not to blame.
    Mistake(String, Vec<Place>),
    /// Something around the translator: a file, a tool that is not there.
    Around(String),
}

impl Refusal {
    fn program(mut places: Vec<Place>) -> Refusal {
        places.sort_by_cached_key(|p| {
            let (file, rest) = p.text.split_once(':').unwrap_or(("", &p.text));
            let line: u32 = rest.split(':').next().and_then(|n| n.parse().ok()).unwrap_or(0);
            (file.to_string(), line, p.text.clone())
        });
        places.dedup_by(|a, b| a.text == b.text && a.methods == b.methods);
        Refusal::Program(places)
    }

    fn mistake(what: impl Into<String>) -> Refusal {
        Refusal::Mistake(what.into(), Vec::new())
    }

    fn places(&self) -> &[Place] {
        match self {
            Refusal::Program(places) | Refusal::Mistake(_, places) => places,
            Refusal::Around(_) => &[],
        }
    }
}

impl From<String> for Refusal {
    fn from(what: String) -> Refusal {
        Refusal::Around(what)
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Refusal::Program(places) => {
                let texts: Vec<&str> = places.iter().map(|p| p.text.as_str()).collect();
                f.write_str(&texts.join("\n"))
            }
            Refusal::Mistake(what, _) | Refusal::Around(what) => f.write_str(what),
        }
    }
}

/// A finished translation.
pub struct Output {
    pub name: String,
    pub main: String,
    /// The helpers that the program uses, if any.
    pub support: Option<String>,
    /// The other files with code, by their names without the `.rs`.
    pub modules: Vec<(String, String)>,
    /// The files that are part of the program, by their paths in the project.
    pub files: Vec<(String, String)>,
    pub overflow_checks: bool,
    /// What it leaves open, in the order of the source.
    pub open: Vec<left::Open>,
    /// Constants whose names also say which class they were of, and their names without that.
    pub longer: Vec<(String, String)>,
}

/// How rustfmt has the code.
const STYLE: [&str; 4] =
    ["--edition", "2024", "--config", "use_small_heuristics=Max,use_field_init_shorthand=true"];

/// The code without the empty lines between constants, or names for types, of one line each.
fn tightened(text: &str) -> String {
    let short = |line: &str| {
        let line = line.strip_prefix("pub ").unwrap_or(line);
        ["const ", "type "].into_iter().find(|w| line.starts_with(w)).filter(|_| line.ends_with(';'))
    };
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::with_capacity(text.len());
    for (i, line) in lines.iter().enumerate() {
        let between = line.is_empty()
            && i > 0
            && lines
                .get(i + 1)
                .is_some_and(|next| short(next).is_some() && short(next) == short(lines[i - 1]));
        if !between {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Those of the resources that the text of a program includes.
fn included(resources: &std::collections::BTreeMap<String, String>, main: &str) -> Vec<(String, String)> {
    let path = |name: &str| format!("resources/{}", name.trim_start_matches('/'));
    let used = |path: &str| main.contains(&format!("include_str!(\"../{path}\")"));
    resources.iter().map(|(name, text)| (path(name), text.clone())).filter(|(p, _)| used(p)).collect()
}

/// Writes the files into the directory.
fn write_files(directory: &Path, files: &[(String, String)]) -> std::io::Result<()> {
    for (path, text) in files {
        let file = directory.join(path);
        std::fs::create_dir_all(file.parent().expect("it is in the directory"))?;
        std::fs::write(file, text)?;
    }
    Ok(())
}

/// Whether the directory is free for a project, or has one that was written here.
pub fn can_write(directory: &Path) -> bool {
    std::fs::read_to_string(directory.join("Cargo.toml")).map_or(true, |m| m.contains(MARK))
}

/// What the manifests that are written here say, and others do not.
const MARK: &str = "the program this was written from";

impl Output {
    /// All of the code, whichever file it is in.
    pub fn code(&self) -> impl Iterator<Item = &str> {
        let modules = self.modules.iter().map(|(_, text)| &**text);
        std::iter::once(&*self.main).chain(modules).chain(self.support.as_deref())
    }

    /// The program with the last touches.
    fn dressed(mut self) -> Output {
        (self.main, self.support) = dressed::dressed(self.main, self.support);
        passed_step("the last touches");
        self
    }

    /// The program in several files, if it is large.
    fn apart(mut self, explain: bool) -> Output {
        let directory = std::env::temp_dir().join(format!("central-files-{}", std::process::id()));
        let externs = kinds::externs(&self.main);
        if let Ok(externs) = externs
            && write_files(&directory, &self.files).is_ok()
            && let Some(apart) = files::apart(
                &directory,
                &self.main,
                self.support.as_deref(),
                &externs,
                &self.longer,
                &|what| {
                    if explain {
                        eprintln!("{what}");
                    }
                },
            )
        {
            (self.main, self.support, self.modules) = (apart.main, apart.support, apart.files);
        }
        let _ = std::fs::remove_dir_all(directory);
        passed_step("the files");
        self
    }

    pub fn write(&self, directory: &Path) -> Result<(), String> {
        let src = directory.join("src");
        let fail = |e: std::io::Error| format!("{}: {e}", directory.display());
        let manifest = directory.join("Cargo.toml");
        if !can_write(directory) {
            return Err(format!("{} has a Cargo project that was not made here", directory.display()));
        }
        std::fs::create_dir_all(&src).map_err(fail)?;
        // The files of the program as it was written before.
        files::remove(&src, &src.join("main.rs"));
        std::fs::create_dir_all(&src).map_err(fail)?;
        std::fs::write(src.join("main.rs"), &self.main).map_err(fail)?;
        for (name, text) in &self.modules {
            files::write(&src, name, text).map_err(fail)?;
        }
        write_files(directory, &self.files).map_err(fail)?;
        let support = src.join("support.rs");
        if let Some(text) = &self.support {
            std::fs::write(support, text).map_err(fail)?;
        }
        let code: Vec<&str> = self.code().collect();
        let checks = self.overflow_checks;
        let text = format!(
            "[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             {}# Whole numbers {} at the end of their range, in every build, as in {MARK}.\n\
             [profile.dev]\noverflow-checks = {checks}\n\n\
             [profile.release]\noverflow-checks = {checks}\nlto = true\ncodegen-units = 1\n\n[workspace]\n",
            self.name,
            dependencies(&code.concat()),
            if checks { "stop the program" } else { "wrap around" },
        );
        std::fs::write(manifest, text).map_err(fail)
    }
}

/// For work on the porter: a Rust program after one of the steps that make it read well, if it does
/// anything to it.
pub fn step(name: &str, text: &str, support: Option<&str>) -> Option<String> {
    use generate::{
        added, adders, alike, apart, asides, assured, attempted, branches, cases, caught, certain, chained,
        changed, defaulted, direct, displayed, fields, flat, function_names, gathered, goes_last, guarded,
        guards, heads, itself, locks, lone, looked, lookups, maker, matched, maybe, narrowed, one_name,
        otherwise, passes_on, peeks, pieces, placed, plainly, repeated, selected, shorter, spared, spelled,
        steady, stripped, sure, tails, through, twins, unbraced, unlocked, unused, usual, walked, which,
        whole,
    };
    let none = HashSet::new();
    let ways = |what| through::through(text, what, &none).map(|(new, _)| new);
    match name {
        "asked" => apart::asked(text, &apart::parts(text)),
        "assured" => assured::assured(text),
        "certain" => certain::certain(text, &none),
        "chained" => chained::chained(text),
        "defaulted" => defaulted::defaulted(text, &none).map(|(new, _)| new),
        "direct" => direct::direct(text),
        "displayed" => displayed::displayed(text, &none).map(|(new, _)| new),
        "elements" => steady::elements(text, &none),
        "heads" => heads::heads(text),
        "itself" => itself::itself(text, &none).map(|(new, _)| new),
        "lent" => steady::lent(text, &none),
        "maybe" => maybe::maybe(text),
        "mostly" => usual::mostly(text),
        "one_name" => one_name::one_name(text),
        "otherwise" => otherwise::otherwise(text),
        "passed_on" => passes_on::passed_on(text),
        "plainly" => plainly::plainly(text),
        "repeated" => repeated::repeated(text),
        "shorter" => shorter::shorter(text),
        "shared" => steady::shared(text, false, &none),
        "shared_lent" => steady::shared(text, true, &none),
        "steady" => steady::steady(text, &none),
        "tails" => tails::tails(text),
        "parts" => steady::parts(text, &none),
        "placed" => placed::placed(text),
        "spared" => spared::spared(text),
        "adders" => adders::adders(text),
        "selected" => selected::selected(text),
        "guarded" => guarded::guarded(text),
        "branches" => branches::branches(text),
        "spelled" => spelled::spelled(text),
        "sure" => sure::sure(text),
        "unbraced" => unbraced::unbraced(text),
        "goes_last" => goes_last::goes_last(text),
        "through" => ways(through::What::Values),
        "through_loans" => ways(through::What::Loans),
        "unused" => unused::unused(text, support, &none).map(|(new, _)| new),
        "which" => which::which(text),
        "taken" => locks::taken(text),
        "peeks" => peeks::peeks(text),
        "made" => maker::made(text, true),
        "usual" => usual::usual(text),
        "whole" => whole::whole(text),
        "cases" => cases::cases(text, &none),
        "gathered" => gathered::gathered(text),
        "flat" => flat::flat(text),
        "attempted" => attempted::attempted(text),
        "caught" => caught::caught(text),
        "guards" => guards::guarded(text, &none),
        "lookups" => lookups::lookups(text),
        "changed" => changed::changed(text),
        "narrowed" => {
            let none = hashbrown::HashMap::new();
            narrowed::narrowed(text, &narrowed::worlds(text), &none).map(|(new, _)| new)
        }
        "names" => function_names::function_names(text),
        "unlocked" => unlocked::unlocked(text),
        "released" => locks::released(text),
        "asides" => asides::asides(text),
        "lone" => lone::lone(text),
        "pieces" => pieces::pieces(text),
        "looked" => looked::looked(text),
        "stripped" => stripped::stripped(text),
        "matched" => matched::matched(text),
        "sized" => walked::sized(text),
        "walked" => walked::walked(text),
        "added" => added::added(text),
        "fields" => fields::named(text),
        "kept" => fields::kept(text),
        "defaults" => fields::defaults(text),
        "cloned" => fields::cloned(text),
        "alike" => alike::merged(text),
        "twins" => twins::merged(text),
        _ => dressed::touch(name, text),
    }
}

/// The user's directory for what can be made again.
pub fn cache() -> PathBuf {
    let set = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    set("XDG_CACHE_HOME")
        .or_else(|| set("HOME").map(|h| h.join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("java-to-rust")
}

/// The crates that the program uses, as `Cargo.toml` names them.
fn dependencies(text: &str) -> String {
    let crates = kinds::crates(text);
    if crates.is_empty() {
        return String::new();
    }
    let lines: String = crates.iter().map(|(name, version)| format!("{name} = {version}\n")).collect();
    format!("[dependencies]\n{lines}\n")
}

/// How many methods a program has that is written in only one way, with as few drafts as possible.
const MANY: usize = 400;

/// When the translation started, where each step is to say when it was done.
static CLOCK: OnceLock<Instant> = OnceLock::new();

/// Says, to someone who wants the explanations, how long everything up to here has taken, and how
/// much of all processors' time.
pub(crate) fn passed_step(step: &str) {
    if let Some(start) = CLOCK.get() {
        let work = worked().map_or(String::new(), |s| format!(" [{s:.1}]"));
        eprintln!("{:7.2} s: {step}{work}", start.elapsed().as_secs_f64());
    }
}

/// The seconds that processors have worked for this process and those that it started, where the
/// system says so.
fn worked() -> Option<f64> {
    let said = std::fs::read_to_string("/proc/self/stat").ok()?;
    // The fields after the name, which can have spaces in it: the times are from the 14th on.
    let times = said.rsplit_once(')')?.1.split_whitespace().skip(11).take(4);
    let ticks: Vec<f64> = times.filter_map(|t| t.parse().ok()).collect();
    Some(ticks.iter().sum::<f64>() / 100.0)
}

/// Says how long each of the passes since the last time has taken.
pub(crate) fn passes_took() {
    explained(&format!("the passes took, in seconds: {}", left::took()));
}

/// Says something else to them.
pub(crate) fn explained(what: &str) {
    if CLOCK.get().is_some() {
        eprintln!("{what}");
    }
}

/// Translates a program in Core's JSON form.
pub fn translate(json: &str, options: &Options) -> Result<Output, Refusal> {
    if options.explain {
        CLOCK.get_or_init(Instant::now);
    }
    let mut reader = serde_json::Deserializer::from_str(json);
    // Long expressions are deep ones.
    reader.disable_recursion_limit();
    let mut program = ir::Program::deserialize(&mut reader)
        .and_then(|p| reader.end().map(|()| p))
        .map_err(|e| format!("not a program in Core: {e}"))?;
    for (i, c) in program.classes.iter_mut().enumerate() {
        c.place = i as u32;
    }
    left::begin();
    shadowed::improve(&mut program);
    selfsame::own(&mut program);
    flags::improve(&mut program);
    held::improve(&mut program);
    heads::improve(&mut program);
    collectors::improve(&mut program);
    phantom::improve(&mut program);
    erased::improve(&mut program);
    any_kind::improve(&mut program);
    characters::improve(&mut program);
    ranges::count(&mut program);
    delegated::improve(&mut program);
    let apart = |done: Output| {
        let done = done.dressed();
        if options.one_file { done } else { done.apart(options.explain) }
    };
    // With functions for the objects that are no more than that, if all of the program works out so. In
    // a large one something is left open either way, and starting again takes as long as all of it.
    let large = program.classes.iter().map(|c| c.methods.len()).sum::<usize>() > MANY;
    if let Some(program) = functional::opened(&program) {
        match left::guarded(|| made(program, options, options.strict || !large)) {
            Err(refusal) if options.explain => eprintln!("no functions for objects:\n{refusal}"),
            Err(_) => {}
            done => return done.map(apart),
        }
    }
    made(program, options, options.strict).map(apart)
}

/// The program in Rust, all of it or, unless it is to be `whole`, with markers for what is refused.
fn made(mut program: ir::Program, options: &Options, whole: bool) -> Result<Output, Refusal> {
    specialize::open(&mut program);
    enums::improve(&mut program);
    passed_step("read");
    let mut closed = specialize::close(&program)?;
    passed_step("closed");
    passes_took();
    if whole {
        return written(&program, closed, options);
    }
    // What is refused becomes a marker, and all is worked out again without it.
    loop {
        match left::guarded(|| written(&program, closed.clone(), options)) {
            Err(refusal) if left::leave(&mut closed, refusal.places()) => {
                if options.explain {
                    eprintln!("left open:\n{refusal}");
                }
            }
            done => return done,
        }
    }
}

/// Writes the program, or says all that stands in the way of that.
fn written(program: &ir::Program, closed: specialize::Closed, options: &Options) -> Result<Output, Refusal> {
    let first = improved(closed)?;
    passed_step("improved");
    passes_took();
    // With the classes that are used by themselves as structs that the enums hold, if that is nicer.
    let apart = parted(&first, options.explain);
    if first.methods.len() > MANY {
        // Writing a large program twice to compare the two takes more than it brings.
        return accepted(program, apart.unwrap_or(first), options);
    }
    let apart = apart.and_then(|p| {
        passed_step("with structs of their own");
        let done = left::guarded(|| accepted(program, p, options));
        passed_step("written with structs of their own");
        if let (Err(refusal), true) = (&done, options.explain) {
            eprintln!("with structs of their own:\n{refusal}");
        }
        done.ok()
    });
    let as_it_is = accepted(program, first, options);
    passed_step("written as it is");
    match (as_it_is, apart) {
        (Ok(one), Some(other)) if !is_nicer(&other, &one) => Ok(one),
        (_, Some(other)) => Ok(other),
        (one, None) => one,
    }
}

/// Whether the first of two ways to write a program is the one that a person would choose.
fn is_nicer(one: &Output, other: &Output) -> bool {
    let count = |of: &Output, what: &str| of.main.matches(what).count();
    let ids = |of: &Output| count(of, "(usize);") + count(of, "unreachable!()");
    let length = |of: &Output| of.main.chars().filter(|c| !c.is_whitespace()).count();
    let most = if ids(one) < ids(other) { 13 } else { 11 };
    ids(one) <= ids(other) && length(one) * 10 <= length(other) * most
}

/// The program with a struct of its own for each class that is used by itself, and that is also one
/// of the kinds of objects of an interface.
fn parted(p: &specialize::Closed, explain: bool) -> Option<specialize::Closed> {
    let mut kept = BTreeSet::new();
    loop {
        let by_itself = among::by_itself(p, &kept);
        let Some((with, emptied)) = &by_itself else { return parted_of(p, explain).map(|(out, _)| out) };
        let (out, held) = parted_of(with, explain).unzip();
        // What the kinds have by themselves is only nicer if most of them are structs of their own.
        let held = held.unwrap_or_default();
        let together = |h: &&String| {
            let mut kinds = 0;
            let apart = with.made(h).inspect(|_| kinds += 1).filter(|k| held.contains(*k)).count();
            apart * 2 < kinds
        };
        let more: Vec<&String> = emptied.iter().filter(together).collect();
        if more.is_empty() {
            return out;
        }
        if explain {
            eprintln!("the kinds stay together: {more:?}");
        }
        kept.extend(more.into_iter().cloned());
    }
}

/// The program with the structs for these classes, as far as that works out, and which ones have one.
fn parted_of(p: &specialize::Closed, explain: bool) -> Option<(specialize::Closed, BTreeSet<String>)> {
    let mut held = BTreeSet::new();
    let mut open = vec![among::alone(p)];
    if open[0].is_empty() {
        return None;
    }
    let told_apart = infer::infer(p).told_apart(p);
    open[0].retain(|a| a.interfaces.is_disjoint(&told_apart) && a.enums.is_disjoint(&told_apart));
    let mut out: Option<specialize::Closed> = None;
    // All at once, and where that does not work out, each half of them.
    while let Some(mut some) = open.pop().filter(|s| !s.is_empty()) {
        let mut all = among::Among::default();
        for a in &some {
            all.enums.extend(a.enums.iter().cloned());
            all.interfaces.extend(a.interfaces.iter().cloned());
        }
        let from = out.as_ref().unwrap_or(p);
        let with = left::guarded(|| {
            let apart = among::apart(from, &all)?;
            let with = unions::hold_constants(&apart, &infer::infer(&apart), &all);
            with.map_err(Refusal::program)
        });
        match with {
            Ok(with) if infer::infer(&with).errors.is_empty() => {
                out = Some(with);
                held.extend(all.enums);
                continue;
            }
            Err(refusal) if explain => eprintln!("no structs of their own: {:?}\n{refusal}", all.enums),
            _ => {}
        }
        if some.len() > 1 {
            let rest = some.split_off(some.len() / 2);
            open.extend([rest, some]);
        }
    }
    out.as_mut().into_iter().for_each(specialize::dissolved);
    out.map(|out| (out, held))
}

/// The program as it was before other ways to keep its objects were tried.
struct First {
    program: specialize::Closed,
    /// What has turned out not to be needed since: it is taken away when someone asks for the program,
    /// which few do.
    less: Vec<Less>,
}

type Less = Box<dyn Fn(&mut specialize::Closed)>;

impl First {
    fn get(&mut self) -> &specialize::Closed {
        for less in std::mem::take(&mut self.less) {
            less(&mut self.program);
        }
        &self.program
    }

    fn without(&mut self, less: impl Fn(&specialize::Closed) -> Option<specialize::Closed> + 'static) {
        self.less.push(Box::new(move |p| *p = less(p).unwrap_or_else(|| p.clone())));
    }
}

/// A repair of all that is of one kind, and where such values are.
type OfKind = (fn(u32) -> Repair, Vec<infer::Spot>);

/// The program in the first way to keep its objects that Rust accepts.
fn accepted(
    program: &ir::Program,
    mut first: specialize::Closed,
    options: &Options,
) -> Result<Output, Refusal> {
    let mut tries = other::Tries::default();
    // In a large program, each draft takes long: what is known of one holds for the next.
    let large = first.methods.len() > MANY;
    if large && let Some(with) = only::flat(&first, |p, class| only::holders(p, class) > 1) {
        first = with;
        if options.explain {
            let mut held: Vec<_> = first.held.iter().map(|(c, n)| (*n, c.as_str())).collect();
            held.sort_by(|a, b| b.cmp(a));
            let held: Vec<String> = held.iter().map(|(n, c)| format!("{c} ({n})")).collect();
            eprintln!("only one: {}", held.join(", "));
        }
        passed_step("what there is one of");
    }
    let mut closed = first.clone();
    let mut first = First { program: first, less: Vec::new() };
    let mut known = HashSet::new();
    let mut followed = false;
    // What is known of kinds of values, which have other numbers each time.
    let mut of_kinds: Vec<OfKind> = Vec::new();
    loop {
        let mut facts = infer::infer(&closed);
        // What has a new name may be what a method finds by itself then.
        if std::mem::take(&mut followed)
            && let Some(with) = passed::improve(&closed, &facts)
        {
            closed = with;
            facts = infer::infer(&closed);
        }
        let unchanged = closed.unchanged();
        facts.positions = positions::find(&closed, &facts);
        let decided = simplify::decided(&closed, &facts.positions);
        drop(unchanged);
        if let Some(with) = decided {
            closed = with;
            if !large {
                continue;
            }
        }
        let unchanged = closed.unchanged();
        facts.set_sizes();
        facts.fixed = layout::fixed(&closed, &facts);
        facts.pointers = pointers::find(&closed, &facts);
        facts.called = failures::called(&closed, &facts);
        facts.within = failures::within(&closed);
        facts.orders = generate::orderly(&closed);
        passed_step("facts");
        for (repair, spots) in of_kinds.drain(..) {
            known.extend(spots.iter().find_map(|s| facts.kind_at(s)).map(repair));
        }
        facts.stacks = ends::stacks(&closed, &facts);
        let asked = ends::asked(&closed, &facts);
        let written = asked.as_ref().unwrap_or(&closed);
        let told = left::told(written);
        let written = told.as_ref().unwrap_or(written);
        let mut next = None;
        let known_names = OnceCell::new();
        tries.go_on();
        let mut write = |ask: Ask| {
            next = match ask {
                Ask::Pool(_, methods) if large => {
                    let known = known_names.get_or_init(|| tries.known(&closed, &facts));
                    return if tries.follow(known, &mut next, methods) { Answer::Later } else { Answer::No };
                }
                Ask::Arrays(node) => {
                    let tied: Vec<_> = facts.tied(node).cloned().collect();
                    if tied.is_empty() {
                        return Answer::No;
                    }
                    first.program.tied.extend(tied.iter().cloned());
                    // Several things can be asked for at once.
                    let mut with = next.take().unwrap_or_else(|| closed.clone());
                    with.tied.extend(tied);
                    Some(with)
                }
                Ask::Whole => return if next.is_some() { Answer::Yes } else { Answer::No },
                Ask::Pool(family, methods) => tries.instead(first.get(), &closed, &facts, family, methods),
                Ask::Unread(fields) => dissolve::without(&closed, fields),
                Ask::Unasked(looked_at, asked) => dissolve::unasked(&closed, looked_at, asked),
            };
            if next.is_some() && options.explain {
                let why = match ask {
                    Ask::Arrays(_) => "containers are in a pool".to_string(),
                    Ask::Pool(family, _) => format!("{} would be in a pool", family.unwrap_or("a container")),
                    Ask::Unread(_) | Ask::Unasked(..) => "nothing reads some of its fields".to_string(),
                    Ask::Whole => String::new(),
                };
                eprintln!("the program is another one, as {why}");
            }
            match ask {
                Ask::Unread(fields) if next.is_some() => {
                    let fields = fields.to_vec();
                    first.without(move |p| dissolve::without(p, &fields));
                }
                Ask::Unasked(looked_at, asked) if next.is_some() => {
                    let (looked_at, asked) = (looked_at.clone(), asked.clone());
                    first.without(move |p| dissolve::unasked(p, &looked_at, &asked));
                }
                _ => {}
            }
            if next.is_some() && !matches!(ask, Ask::Pool(..)) {
                tries.changed();
            }
            if next.is_some() { Answer::Yes } else { Answer::No }
        };
        let done =
            left::guarded(|| oracle::settle(program, written, &facts, options, &mut known, &mut write));
        drop(unchanged);
        known.retain(|r| {
            let (repair, kind): (fn(u32) -> Repair, u32) = match r {
                Repair::PoolNode(kind) => (Repair::PoolNode, *kind),
                Repair::Several(kind) => (Repair::Several, *kind),
                Repair::Changing(kind) => (Repair::Changing, *kind),
                _ => return true,
            };
            of_kinds.push((repair, facts.spots(kind)));
            false
        });
        // Records can be compared by what they are given for it.
        if let (true, Err(refusal)) = (next.is_none(), &done) {
            let of_places = refusal.places().iter().flat_map(|p| &p.records);
            let records: Vec<String> =
                of_places.collect::<std::collections::BTreeSet<_>>().into_iter().cloned().collect();
            if spelled::improve(&mut closed, &records) {
                first.less.push(Box::new(move |p| _ = spelled::improve(p, &records)));
                tries.changed();
                continue;
            }
        }
        // What is refused of a large program is left open where it is.
        if let (true, Err(refusal)) = (large && !options.strict && next.is_none(), &done)
            && left::leave(&mut closed, refusal.places())
        {
            let places = refusal.places().to_vec();
            first.less.push(Box::new(move |p| _ = left::leave(p, &places)));
            if options.explain {
                eprintln!("left open in a large program:\n{refusal}");
            }
            continue;
        }
        if !large {
            known.clear();
            of_kinds.clear();
        }
        match (done, next) {
            (Ok(Some(done)), _) => return Ok(done),
            (_, Some(next)) => (closed, followed) = (next, true),
            // Rust may still take the program as it was.
            (Err(_), None) if tries.give_up() => closed = first.get().clone(),
            (Err(e), None) => return Err(e),
            (Ok(None), None) => unreachable!("another way was found"),
        }
    }
}

/// The program with a type for each place that holds values of unlike kinds, and with better homes
/// for some of what it keeps.
fn improved(mut closed: specialize::Closed) -> Result<specialize::Closed, Refusal> {
    if let Some(with) = left::tried("renewed", || renewed::improve(&closed)).flatten() {
        closed = with;
    }
    if let Some(with) = left::tried("paired", || paired::improve(&closed)).flatten() {
        closed = with;
    }
    if let Some(with) = left::tried("belongs", || belongs::improve(&closed)).flatten() {
        closed = with;
    }
    passed_step("  belongs");
    left::passes(&mut closed, |p| {
        left::pass("statics", p, constants::improve);
        left::pass("alone", p, alone::improve);
        left::pass("drained", p, drained::improve);
        left::pass("ahead", p, ahead::improve);
        left::pass("made", p, made::improve);
        left::pass("rest", p, rest::improve);
        left::pass("distances", p, distances::improve);
    });
    passed_step("  constants, ahead, made");
    let mut facts = infer::infer(&closed);
    if !facts.errors.is_empty()
        && let Some(with) = left::tried("collections", || collections::improve(&closed, &facts)).flatten()
    {
        facts = infer::infer(&with);
        closed = with;
    }
    if let Some(with) = shortcuts::improve(&closed, &facts) {
        facts = infer::infer(&with);
        closed = with;
    }
    match unions::make(&closed, &facts) {
        Ok(None) => {}
        Ok(Some(with)) => {
            facts = infer::infer(&with);
            closed = with;
        }
        Err(errors) => facts.errors = errors,
    }
    passed_step("  unions");
    let among = among::find(&closed);
    if facts.errors.is_empty() && !among.enums.is_empty() {
        let all = among::apart(&closed, &among)?;
        match unions::hold_constants(&all, &infer::infer(&all), &among) {
            Ok(with) => {
                facts = infer::infer(&with);
                closed = with;
            }
            Err(errors) => facts.errors = errors,
        }
    }
    passed_step("  among");
    type Pass = (&'static str, fn(&specialize::Closed, &infer::Facts) -> Option<specialize::Closed>);
    let passes: &[Pass] = &[
        ("casts that nobody sees fail", failures::without_tests),
        ("sentinels", sentinels::improve),
        ("truths", truths::improve),
        ("turned", turned::improve),
        ("carried", carried::improve),
        ("ordered", ordered::improve),
        ("instead", instead::improve),
        ("twice", twice::improve),
        ("given", given::improve),
        ("spent", spent::improve),
        ("entries", entries::looked_up),
        ("keyed", keyed::walked),
        ("keyed values", keyed::with_values),
        ("passed", passed::improve),
        ("entire", entire::improve),
        ("usually", usually::improve),
        ("layout", layout::improve),
        ("asked", asked::improve),
        ("parts", parts::improve),
        ("latest", latest::improve),
        ("lettered", lettered::improve),
        ("letters", letters::improve),
        ("waits", waits::improve),
        ("guards", guards::improve),
        ("octets", octets::improve),
    ];
    for &(name, improve) in passes {
        if facts.errors.is_empty()
            && let Some(with) = left::tried(name, || improve(&closed, &facts)).flatten()
        {
            facts = infer::infer(&with);
            closed = with;
        }
        passed_step(&format!("  {name}"));
    }
    if !facts.errors.is_empty() {
        return Err(Refusal::program(facts.errors));
    }
    passed_step("  passed, layout, asked, parts");
    let with = left::tried("missing", || missing::improve(&closed, || positions::find(&closed, &facts)));
    if let Some(with) = with.flatten() {
        facts = infer::infer(&with);
        closed = with;
    }
    passed_step("  missing");
    left::pass("low bits", &mut closed, |p| {
        low_bits::plain(p);
        true
    });
    let steps = [
        ("wider", wider::improve as fn(&_, &_) -> _),
        ("floors", floors::improve),
        ("until", until::improve),
        ("once", once::improve),
    ];
    for (name, improve) in steps {
        if let Some(with) = left::tried(name, || improve(&closed, &facts)).flatten() {
            facts = infer::infer(&with);
            closed = with;
        }
        passed_step(&format!("  {name}"));
    }
    let mut out = closed;
    guards::unmark(&mut out);
    simplify::there_first(&mut out);
    left::pass("around", &mut out, around::improve);
    left::pass("young", &mut out, |p| {
        young::share(p);
        true
    });
    Ok(out)
}
