//! The last look at the program: what clippy knows how to say more simply is said that way, if
//! clippy is there. A change stays only if the program still builds with it.

mod elements;
mod functions;
mod impls;
mod inferred;
mod leftover;
mod lifetimes;
mod unread;

use crate::generate::{closing, split};
use crate::oracle::known_bodies::{Accepted, Look};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::process::{Command, Stdio};

/// Some changes that belong together, each in a file, at a place in it.
#[derive(Clone)]
struct Change(Vec<Part>);

/// Whether it is in the program itself, where it starts and ends, and what comes there.
type Part = (bool, usize, usize, String);

#[derive(Clone)]
pub struct Texts {
    pub main: String,
    pub support: Option<String>,
}

/// Rustc and clippy, and what they know of the program already.
pub struct Tools<'a> {
    pub directory: &'a Path,
    pub externs: Vec<String>,
    /// The functions of a large program that rustc accepts.
    pub accepted: &'a RefCell<Accepted>,
    /// Those that clippy has nothing to say about.
    quiet: RefCell<Accepted>,
    /// Whether they are left out where they look for what is new.
    spares: Cell<bool>,
}

impl Tools<'_> {
    pub fn new<'a>(directory: &'a Path, externs: Vec<String>, accepted: &'a RefCell<Accepted>) -> Tools<'a> {
        Tools { directory, externs, accepted, quiet: RefCell::default(), spares: Cell::new(true) }
    }

    /// A large text without what the tool knows, or with all of it.
    fn look(&self, known: &RefCell<Accepted>, texts: &Texts, all: bool) -> Option<Look> {
        let support = texts.support.as_deref().unwrap_or_default();
        let look = || known.borrow().look(&texts.main, support, all || !self.spares.get());
        (texts.main.len() > crate::oracle::known_bodies::LARGE).then(look)
    }
}

/// Beyond what clippy looks at by itself.
const MORE: &[&str] = &[
    "bool_to_int_with_if",
    "explicit_iter_loop",
    "if_not_else",
    "implicit_clone",
    "manual_let_else",
    "manual_midpoint",
    "manual_string_new",
    "map_unwrap_or",
    "range_minus_one",
    "range_plus_one",
    "redundant_clone",
    "redundant_closure_for_method_calls",
    "redundant_else",
    "semicolon_if_nothing_returned",
    "single_match_else",
    "uninlined_format_args",
    "unnested_or_patterns",
    "use_self",
];

/// Of so many changes, some are wrong.
const MANY: usize = 200;

/// How often clippy looks at what came of its advice.
const ROUNDS: usize = 6;

/// What it proposes against what the program needs, or what is a matter of taste.
const LESS: &[&str] = &["needless_range_loop", "too_many_arguments"];

/// What clippy proposes without being sure of it, and what the build settles.
const MAYBE: &[&str] = &["ptr_arg", "question_mark"];

/// Names stand in the text that they fill in, also where other parts of it are more than names.
const SETTINGS: &str = "allow-mixed-uninlined-format-args = false\n";

/// The program with what clippy knows, which has `seen` all of it.
pub fn polished(tools: &Tools, texts: Texts, seen: Option<Seen>) -> Texts {
    let large = texts.main.len() > crate::oracle::known_bodies::LARGE;
    let Some(better) = simpler(tools, texts.clone(), seen, large) else {
        // What they were not shown again was not as they knew it.
        tools.spares.set(false);
        let seen = look(tools, &texts, true);
        return simpler(tools, texts.clone(), seen, false).unwrap_or(texts);
    };
    better
}

/// The program with what clippy knows. `None` if it does not build then; all of it is only looked at
/// for that if it is to be `seen`.
fn simpler(tools: &Tools, mut texts: Texts, seen: Option<Seen>, seen_whole: bool) -> Option<Texts> {
    let looked = |texts: &Texts, all: bool| look(tools, texts, all).filter(|s| s.builds);
    let Some(mut seen) = seen.filter(|s| s.builds) else { return Some(texts) };
    // The fields that nothing reads: who sees only some of the functions cannot tell.
    let mut fields = Vec::new();
    // What clippy says again after it was tried is what the program does not build with.
    let mut asked: BTreeSet<(String, String)> = BTreeSet::new();
    let mut forgotten: BTreeSet<unread::Unread> = BTreeSet::new();
    for _ in 0..ROUNDS {
        let mut changes = std::mem::take(&mut seen.changes);
        changes.extend(elements::lent(&texts.main));
        changes.retain(|c| !asked.contains(&shown(&texts, c)));
        let changes = apart(changes);
        asked.extend(changes.iter().map(|c| shown(&texts, c)));
        fields = std::mem::take(&mut seen.unread).unwrap_or(fields);
        if changes.is_empty() {
            fields.retain(|field| forgotten.insert(field.clone()));
            let found = fewer_fields(&texts, &fields, &|texts| looked(texts, false));
            let Some((better, next)) = found else { break };
            (texts, seen) = (better, next);
            continue;
        }
        crate::passed_step(&format!("  clippy knows better in {} places", changes.len()));
        // Most of the time all of them are fine, and clippy has already seen what comes next.
        if changes.len() < MANY {
            let better = changed(&texts, &changes);
            if let Some(next) = looked(&better, false) {
                (texts, seen) = (better, next);
                continue;
            }
        }
        // Where none of them can stay, clippy has nothing more to say.
        let Some(better) = tried(tools, &texts, &changes) else { break };
        let Some(next) = looked(&better, false) else { break };
        (texts, seen) = (better, next);
    }
    crate::passed_step("  what clippy is sure of");
    let mut maybe = seen.maybe;
    maybe.extend(arrays(&texts.main));
    let maybe = apart(maybe);
    if !maybe.is_empty() {
        texts = tried(tools, &texts, &maybe).unwrap_or(texts);
    }
    crate::passed_step("  what clippy proposes");
    let texts = functions::written_out(tools, texts);
    crate::passed_step("  functions written out");
    let texts = inferred::fewer(tools, texts);
    crate::passed_step("  types that rustc knows");
    let texts = lifetimes::shorter(tools, texts);
    crate::passed_step("  lifetimes that rustc knows");
    let texts = impls::needed(tools, texts);
    crate::passed_step("  helpers for the types that need them");
    // What came of all that can be said more simply, too.
    let Some(last) = looked(&texts, true) else { return (!seen_whole).then_some(texts) };
    let last = apart(last.changes);
    let better = if last.is_empty() { None } else { tried(tools, &texts, &last) };
    let fine =
        |better: &Texts| !seen_whole || said_of(tools, better, true).is_some_and(|r| errors(&r).is_empty());
    Some(better.filter(fine).unwrap_or(texts))
}

/// The program without the fields that nothing reads, and what is said of it: all of them at once if it
/// builds like that, or else each that it does without.
fn fewer_fields(
    texts: &Texts,
    fields: &[unread::Unread],
    looked: &dyn Fn(&Texts) -> Option<Seen>,
) -> Option<(Texts, Seen)> {
    let without = |texts: &Texts, fields: &[unread::Unread]| {
        let less = |main: Option<String>, field| {
            unread::without(main.as_deref().unwrap_or(&texts.main), field).or(main)
        };
        let main = fields.iter().fold(None, less)?;
        let less = Texts { main, support: texts.support.clone() };
        looked(&less).map(|seen| (less, seen))
    };
    let mut out = if fields.len() > 1 { without(texts, fields) } else { None };
    if out.is_none() {
        for field in fields {
            let from = out.as_ref().map_or(texts, |(better, _)| better);
            out = without(from, std::slice::from_ref(field)).or(out);
        }
    }
    out
}

/// The lines that a change is in, and what it puts there.
fn shown(texts: &Texts, change: &Change) -> (String, String) {
    let (mut lines, mut new) = (String::new(), String::new());
    for (main, start, end, with) in &change.0 {
        let text = if *main { &texts.main } else { texts.support.as_deref().unwrap_or_default() };
        let from = text[..*start].rfind('\n').map_or(0, |n| n + 1);
        let to = text[*end..].find('\n').map_or(text.len(), |n| end + n);
        lines.push_str(&text[from..to]);
        new.push_str(with);
        new.push('\n');
    }
    (lines, new)
}

/// The code without the ways to what every program knows by its name, or `main` does.
fn known_names(code: &str, main: &str) -> String {
    let mut code = code.to_string();
    for (module, name) in [("string", "String"), ("string", "ToString"), ("vec", "Vec"), ("option", "Option")]
    {
        code = code.replace(&format!("std::{module}::{name}::"), &format!("{name}::"));
    }
    if let Some((_, rest)) = code.split_once("support::")
        && let Some((name, _)) = rest.split_once("::")
        && main.lines().any(|l| l.starts_with("use support::") && crate::generate::mentions(l, name))
    {
        code = code.replace(&format!("support::{name}::"), &format!("{name}::"));
    }
    code
}

/// Where in the program each error of a report is, the place itself first, and what is said of it.
fn errors(report: &str) -> Vec<Vec<(usize, String)>> {
    let known: Vec<Value> = report.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let errors = known.iter().filter(|d| d["level"] == "error");
    let mut out: Vec<Vec<(usize, String)>> = Vec::new();
    let mut other = false;
    for d in errors {
        let mut all: Vec<&Value> = d["spans"].as_array().into_iter().flatten().collect();
        // Those without a place count the others.
        if all.is_empty() {
            other = true;
            continue;
        }
        all.sort_by_key(|s| s["is_primary"] != true);
        let main =
            all.into_iter().filter(|s| s["file_name"].as_str().is_some_and(|f| f.ends_with("main.rs")));
        let label = |s: &Value| s["label"].as_str().unwrap_or_default().to_string();
        out.push(main.filter_map(|s| Some((s["byte_start"].as_u64()? as usize, label(s)))).collect());
    }
    if out.is_empty() && other {
        out.push(Vec::new());
    }
    out
}

/// How many elements a local array has at most.
const FEW: usize = 64;

/// What a slice can do, too.
const OF_SLICES: [&str; 20] = [
    "binary_search",
    "chunks",
    "concat",
    "contains",
    "fill",
    "first",
    "get",
    "is_empty",
    "iter",
    "iter_mut",
    "join",
    "last",
    "len",
    "reverse",
    "sort",
    "sort_by",
    "sort_by_key",
    "sort_unstable",
    "swap",
    "windows",
];

/// `let costs = vec![3, 1, 2];` as an array, where the program only looks into it and lends it.
fn arrays(main: &str) -> Vec<Change> {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    // `count(&[])` for `count(&Vec::new())`
    let empty = main.match_indices("&Vec::new()").map(|(at, new)| (at + 1, at + new.len()));
    let mut out: Vec<Change> =
        empty.map(|(from, to)| Change(vec![(true, from, to, "[]".to_string())])).collect();
    for (at, _) in main.match_indices(" = vec![") {
        let line = main[..at].rfind('\n').map_or(0, |n| n + 1);
        let Some(name) = main[line..at].trim_start().strip_prefix("let ") else { continue };
        let name = name.trim_start_matches("mut ");
        let (name, ty) = name.split_once(": ").map_or((name, None), |(n, t)| (n, Some(t)));
        let start = at + " = vec!".len();
        let Some(end) = closing(&main[start..]).map(|n| start + n) else { continue };
        let Some(items) = split(&main[start + 1..end]) else { continue };
        let rest = &main[end + 1..];
        // `vec![0; n]` has no commas and is of any length.
        let several = main[start + 1..end].contains(',') && !items.iter().any(|i| i.contains(';'));
        if !name.chars().all(is_name) || !several || items.len() > FEW || !rest.starts_with(';') {
            continue;
        }
        let rest = &rest[..block(rest)];
        let looks = rest.match_indices(name).all(|(i, _)| {
            let (before, after) = (&rest[..i], &rest[i + name.len()..]);
            if before.ends_with(is_name) || before.ends_with('.') || after.starts_with(is_name) {
                return true;
            }
            match after.strip_prefix('.') {
                Some(call) => OF_SLICES.contains(&call.split(|c| !is_name(c)).next().unwrap_or_default()),
                None => {
                    after.starts_with('[')
                        || before.ends_with('&')
                        || before.ends_with("&mut ")
                        || before.ends_with(" in ")
                }
            }
        });
        if looks {
            let mut change = vec![(true, at + " = ".len(), start + 1, "[".into())];
            if let Some(ty) = ty {
                let Some(of) = ty.strip_prefix("Vec<").and_then(|t| t.strip_suffix('>')) else { continue };
                change.push((true, at - ty.len(), at, format!("[{of}; {}]", items.len())));
            }
            out.push(Change(change));
        }
    }
    out
}

/// Where the block that the text is in ends.
fn block(text: &str) -> usize {
    let mut end = text.len();
    let mut depth = 0;
    for (i, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            end = i;
            break;
        }
    }
    end
}

/// Whether what a lint makes of a part of the text is an improvement there.
fn better(lint: &str, text: &str, part: std::ops::Range<usize>, new: &str) -> bool {
    match lint {
        // `x = x + next(..)` reads `x` first, and `x += next(..)` last.
        "assign_op_pattern" => settled(new),
        // `|a, b| a.max(b)` says more than `std::cmp::Ord::max`.
        "redundant_closure" | "redundant_closure_for_method_calls" => !new.contains("std::cmp::"),
        // `x; list; i;` for a test that nothing is done with: it can still fail.
        "unnecessary_operation" => !new.trim_end_matches(';').contains(';'),
        // `if a != b` is as good as `if a == b`.
        "if_not_else" => text[part].starts_with("if !"),
        // The type of a field has its name.
        "use_self" => {
            let mut items = text[..part.start].rmatch_indices('\n').map(|(i, _)| &text[i + 1..]);
            let item = items.find(|l| l.starts_with(|c: char| c.is_alphabetic())).unwrap_or(text);
            !["struct ", "enum ", "pub struct ", "pub enum "].iter().any(|k| item.starts_with(k))
        }
        // An inner loop runs faster over a range without its end.
        "range_plus_one" => {
            let line = text[..part.start].rfind('\n').map_or(0, |n| n + 1);
            let header = text[line..part.start].trim_start();
            let Some(body) = text[part.end..].find('{').map(|n| part.end + n) else { return true };
            if !header.starts_with("for ") || text[part.end..body].contains('\n') {
                return true;
            }
            let body = &text[body + 1..];
            let body = &body[..block(body)];
            ["for ", "while ", "loop ", "println!"].iter().any(|k| body.contains(k))
        }
        _ => true,
    }
}

/// Whether the expression runs no code of the program's.
fn settled(code: &str) -> bool {
    const PURE: [&str; 9] = ["abs", "cos", "exp", "len", "max", "min", "powi", "sin", "sqrt"];
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '!';
    !code.contains('{')
        && code.match_indices('(').all(|(i, _)| {
            let name = code[..i].rsplit(|c| !word(c)).next().unwrap_or_default();
            name.is_empty() || PURE.contains(&name)
        })
}

/// What clippy says of a program.
#[derive(Default)]
pub struct Seen {
    pub builds: bool,
    changes: Vec<Change>,
    maybe: Vec<Change>,
    /// The fields that nothing reads, where all of the program was looked at.
    unread: Option<Vec<unread::Unread>>,
    /// What does not go together with the others.
    later: Vec<Change>,
}

/// The texts with the changes that they still build with.
fn tried(tools: &Tools, texts: &Texts, changes: &[Change]) -> Option<Texts> {
    let better = changed(texts, changes);
    let wrong = errors(&built(tools, &better)?);
    if wrong.is_empty() {
        return Some(better);
    }
    if changes.len() == 1 {
        return None;
    }
    if let Some(better) = by_function(tools, texts, changes, &wrong) {
        return Some(better);
    }
    // The later ones first: the places of those before them stay.
    let (a, b) = changes.split_at(changes.len() / 2);
    let half = tried(tools, texts, b);
    let texts = half.as_ref().unwrap_or(texts);
    tried(tools, texts, a).or(half)
}

/// The same, where each error is in a function that is changed: what is wrong is looked for in all of
/// those functions at once. `None` if that does not lead anywhere.
fn by_function(
    tools: &Tools,
    texts: &Texts,
    changes: &[Change],
    wrong: &[Vec<(usize, String)>],
) -> Option<Texts> {
    let functions = functions_of(&texts.main);
    let around = |at: usize| functions.partition_point(|f| *f <= at);
    // The functions that the errors are in, in the text before the changes.
    let faulty = |changes: &[Change], wrong: &[Vec<(usize, String)>]| -> Option<BTreeSet<usize>> {
        wrong.iter().map(|spans| Some(around(before(changes, spans.first()?.0)))).collect()
    };
    let of = |c: &Change| c.0.iter().find(|p| p.0).map(|p| around(p.1));
    let bad = faulty(changes, wrong)?;
    let mut fine: Vec<Change> = Vec::new();
    let mut open: BTreeMap<usize, Vec<Vec<Change>>> = BTreeMap::new();
    for c in changes {
        match of(c).filter(|f| bad.contains(f)) {
            Some(f) => open.entry(f).or_insert_with(|| vec![Vec::new()])[0].push(c.clone()),
            None => fine.push(c.clone()),
        }
    }
    if open.len() < bad.len() {
        return None;
    }
    // Those of a function that are wrong together are looked at in halves.
    let halves = |sets: &mut Vec<Vec<Change>>| {
        let Some(mut set) = sets.pop().filter(|s| s.len() > 1) else { return };
        let other = set.split_off(set.len() / 2);
        sets.extend([other, set]);
    };
    open.values_mut().for_each(halves);
    loop {
        let mut trial = fine.clone();
        trial.extend(open.values().filter_map(|sets| sets.last()).flatten().cloned());
        let better = changed(texts, &trial);
        let wrong = errors(&built(tools, &better)?);
        if wrong.is_empty() && open.values().all(|sets| sets.len() < 2) {
            return Some(better);
        }
        let bad = faulty(&trial, &wrong)?;
        if bad.iter().any(|f| open.get(f).is_none_or(Vec::is_empty)) {
            return None;
        }
        for (f, sets) in &mut open {
            if bad.contains(f) { halves(sets) } else { fine.extend(sets.pop().into_iter().flatten()) }
        }
    }
}

/// Where the functions of a program start, as rustfmt writes them.
fn functions_of(main: &str) -> Vec<usize> {
    let mut at = 0;
    let mut out = Vec::new();
    for line in main.split_inclusive('\n') {
        let bare = line.trim_start();
        let words = bare.strip_prefix("pub ").unwrap_or(bare);
        let words = words.strip_prefix("const ").unwrap_or(words);
        // What comes after a function on the outside is not in it.
        if line.len() - bare.len() <= 4 && words.starts_with("fn ")
            || !line.starts_with([' ', '}', ')', '\n'])
        {
            out.push(at);
        }
        at += line.len();
    }
    out
}

/// The place in the text before the changes that `at` in the text with them comes from.
fn before(changes: &[Change], at: usize) -> usize {
    let mut parts: Vec<&Part> = changes.iter().flat_map(|c| &c.0).filter(|p| p.0).collect();
    parts.sort_by_key(|p| (p.1, p.2));
    let mut more = 0isize;
    for (_, start, end, new) in parts {
        let from = start.wrapping_add_signed(more);
        if at < from {
            break;
        }
        if at < from + new.len() {
            return *start;
        }
        more += new.len() as isize - (end - start) as isize;
    }
    at.wrapping_add_signed(-more)
}

fn changed(texts: &Texts, changes: &[Change]) -> Texts {
    let mut parts: Vec<&Part> = changes.iter().flat_map(|c| &c.0).collect();
    parts.sort_by_key(|p| std::cmp::Reverse((p.1, p.2)));
    let mut out = Texts { main: texts.main.clone(), support: texts.support.clone() };
    for (main, start, end, text) in parts {
        let whole = if *main { Some(&mut out.main) } else { out.support.as_mut() };
        if let Some(whole) = whole {
            whole.replace_range(*start..*end, text);
        }
    }
    out
}

/// Those that do not touch each other, in the order of the text.
fn apart(mut changes: Vec<Change>) -> Vec<Change> {
    changes.sort_by_key(|c| c.0.iter().map(|p| (!p.0, p.1)).min());
    let mut taken: Vec<(bool, usize, usize)> = Vec::new();
    changes.retain(|c| {
        // All of what a change is about: another one in between would move with it.
        let of = |main: bool| {
            let mine = || c.0.iter().filter(move |p| p.0 == main);
            Some((main, mine().map(|p| p.1).min()?, mine().map(|p| p.2).max()?))
        };
        let mine: Vec<_> = [of(true), of(false)].into_iter().flatten().collect();
        let free = mine.iter().all(|m| taken.iter().all(|t| t.0 != m.0 || t.2 <= m.1 || m.2 <= t.1));
        if free {
            taken.extend(mine);
        }
        free
    });
    changes
}

/// What clippy has to say, a line of JSON for each thing. `None` where there is no clippy.
fn report(tools: &Tools, texts: &Texts, look: Option<&Look>) -> Option<String> {
    let mut lints = vec!["--cap-lints".to_string(), "warn".into()];
    lints.extend(MORE.iter().flat_map(|l| ["-W".to_string(), format!("clippy::{l}")]));
    lints.extend(LESS.iter().flat_map(|l| ["-A".to_string(), format!("clippy::{l}")]));
    said("clippy-driver", tools, texts, look, &lints)
}

/// The same for whether the program builds, which rustc knows sooner. In a large one, that is only
/// looked for in what rustc does not know yet.
fn built(tools: &Tools, texts: &Texts) -> Option<String> {
    said_of(tools, texts, false)
}

/// The same, or for all of a large one.
fn said_of(tools: &Tools, texts: &Texts, all: bool) -> Option<String> {
    let look = tools.look(tools.accepted, texts, all);
    let report = said("rustc", tools, texts, look.as_ref(), &["--cap-lints".to_string(), "allow".into()])?;
    if let Some(look) = look {
        let checked = crate::oracle::read(&report);
        checked.taught(&mut tools.accepted.borrow_mut(), &look);
    }
    Some(report)
}

fn said(tool: &str, tools: &Tools, texts: &Texts, look: Option<&Look>, lints: &[String]) -> Option<String> {
    let directory = tools.directory.join("polish");
    std::fs::create_dir_all(&directory).ok()?;
    let less = look.and_then(|l| Some((l.text.as_ref()?, texts.main.len() - l.spared)));
    let (main, size) = less.unwrap_or((&texts.main, texts.main.len()));
    std::fs::write(directory.join("main.rs"), main).ok()?;
    std::fs::write(directory.join("support.rs"), texts.support.as_deref().unwrap_or_default()).ok()?;
    std::fs::write(directory.join("clippy.toml"), SETTINGS).ok()?;
    let mut run = Command::new(tool);
    run.env("CLIPPY_CONF_DIR", &directory);
    crate::oracle::with_threads(&mut run, size);
    run.args(&tools.externs).args(["--edition", "2024", "--error-format=json", "--emit=metadata"]);
    // What clippy takes for a mistake, such as `x == x`, is one of the program, which still builds.
    run.arg("--out-dir").arg(&directory).arg(directory.join("main.rs")).args(lints);
    run.stdin(Stdio::null()).stdout(Stdio::null());
    // Checks of the translator look at the same texts again and again.
    let kept = std::env::var_os("CENTRAL_CHECKED").map(|d| {
        let mut h = std::hash::DefaultHasher::new();
        (tool, main, &texts.support, lints, SETTINGS).hash(&mut h);
        std::path::PathBuf::from(d).join(format!("{tool}-{:016x}", h.finish()))
    });
    Some(match kept.as_ref().and_then(|k| std::fs::read_to_string(k).ok()) {
        Some(report) => report,
        None => {
            let run = run.output().ok()?;
            crate::passed_step(&format!("    {tool}"));
            let mut report = String::from_utf8_lossy(&run.stderr).into_owned();
            if !run.status.success() {
                report.push_str("{\"level\": \"error\"}\n");
            }
            if let Some(kept) = kept {
                let part = kept.with_extension(std::process::id().to_string());
                let _ = std::fs::write(&part, &report).and_then(|()| std::fs::rename(&part, &kept));
            }
            report
        }
    })
}

/// What clippy says about the functions that it does not know yet, or about all of the program.
/// `None` where there is no clippy.
pub fn look(tools: &Tools, texts: &Texts, all: bool) -> Option<Seen> {
    let Some(look) = tools.look(&tools.quiet, texts, all) else {
        return read(&report(tools, texts, None)?, texts, true);
    };
    let mut seen = read(&report(tools, texts, Some(&look))?, texts, look.text.is_none())?;
    if !seen.builds {
        return Some(seen);
    }
    if look.text.is_none() {
        let support = texts.support.as_deref().unwrap_or_default();
        let whole = tools.accepted.borrow().look(&texts.main, support, true);
        tools.accepted.borrow_mut().learn(&whole, Some(&[]));
    }
    // What nothing uses, or does nothing, may only be so without what clippy was not shown.
    let known = |c: &Change| look.text.is_none() || c.0.iter().all(|p| p.0 && look.has(p.1));
    seen.changes.retain(known);
    seen.maybe.retain(known);
    let places = |c: &Change| c.0.iter().filter(|p| p.0).map(|p| p.1).collect();
    let said = seen.changes.iter().chain(&seen.maybe).chain(&seen.later);
    let mut open: Vec<Vec<usize>> = said.map(places).collect();
    open.retain(|places| places.first().is_some_and(|at| look.has(*at)));
    tools.quiet.borrow_mut().learn(&look, Some(&open));
    Some(seen)
}

/// What a report of clippy's says that can be done.
fn read(report: &str, texts: &Texts, whole: bool) -> Option<Seen> {
    let mut out = Seen { builds: true, unread: whole.then(Vec::new), ..Seen::default() };
    // An `else` after a `return` can go, and so can the `return` before an `else`, but not both.
    let mut elses = Vec::new();
    let mut returns = false;
    for line in report.lines() {
        let Ok(d) = serde_json::from_str::<Value>(line) else { continue };
        if d["level"] == "error" {
            let said = d["rendered"].as_str().unwrap_or("clippy fails");
            crate::explained(&format!("clippy does not get through: {said}"));
            return Some(Seen::default());
        }
        let lint = d["code"]["code"].as_str().unwrap_or_default().trim_start_matches("clippy::");
        if lint == "dead_code" {
            if let Some(unread) = &mut out.unread {
                unread.extend(unread::told(&d, &texts.main));
            }
            continue;
        }
        if let Some(change) = leftover::change(lint, &d, &texts.main) {
            out.changes.push(change);
            continue;
        }
        for child in d["children"].as_array().into_iter().flatten() {
            let spans: Vec<&Value> = child["spans"].as_array().into_iter().flatten().collect();
            let sure = |s: &&Value| s["suggestion_applicability"] == "MachineApplicable";
            let changes = match spans.iter().all(sure) {
                _ if spans.is_empty() => continue,
                true => &mut out.changes,
                false if MAYBE.contains(&lint) => &mut out.maybe,
                false => continue,
            };
            let part = |s: &Value| {
                let file = s["file_name"].as_str()?;
                let at = |k: &str| s[k].as_u64().map(|n| n as usize);
                let main = file.ends_with("main.rs");
                let known = main || file.ends_with("support.rs");
                let text = known_names(s["suggested_replacement"].as_str()?, &texts.main);
                known.then_some((main, at("byte_start")?, at("byte_end")?, text))
            };
            let Some(mut parts) = spans.into_iter().map(part).collect::<Option<Vec<_>>>() else { continue };
            let whole = |p: &(bool, usize, usize, String)| {
                let text = if p.0 { &texts.main } else { texts.support.as_deref().unwrap_or_default() };
                better(lint, text, p.1..p.2, &p.3)
            };
            if !parts.iter().all(whole) {
                continue;
            }
            // A name that nothing uses is only a test.
            if lint == "unused_variables"
                && let [(main, start, ..)] = &parts[..]
                && let text = if *main { &texts.main } else { texts.support.as_ref()? }
                && let Some((from, to, test)) = crate::trim::without_name(text, *start)
            {
                parts = vec![(*main, from, to, test)];
            }
            // `0..=(n as usize)`: nothing binds less than a range does.
            parts.iter_mut().filter(|p| lint == "range_plus_one" && p.3.ends_with(')')).for_each(|p| {
                if let Some(at) = p.3.find("..=(").map(|at| at + "..=".len())
                    && closing(&p.3[at..]).is_some_and(|end| at + end + 1 == p.3.len())
                {
                    p.3.pop();
                    p.3.remove(at);
                }
            });
            // What a function takes is known where it goes.
            parts.iter_mut().filter(|_| lint == "manual_is_ascii_check").for_each(|p| {
                for kind in [": char", ": &char"] {
                    p.3 = p.3.strip_suffix(kind).unwrap_or(&p.3).to_string();
                }
            });
            changes.push(Change(parts));
            returns |= lint == "needless_return";
            if lint == "redundant_else" {
                elses.push(out.changes.len() - 1);
            }
            break;
        }
    }
    for i in elses.into_iter().rev().filter(|_| returns) {
        let change = out.changes.remove(i);
        out.later.push(change);
    }
    Some(out)
}
