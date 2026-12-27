//! A large program in several files, each about one subject.
//!
//! What a program declares, and each method of a type that is larger than a file, goes to what it has
//! most to do with: a function to the only one that calls it, or to the type that it is about, and
//! small types to those that have them. That is told by who names whom, not by where the program that
//! this one was written from had it. A file is called after its main type, or after what its types or
//! functions have in common.

use crate::generate::edits::{At, Edits, at};
use crate::generate::snake;
use crate::generate::syntax::{names_in, parsed, type_name};
use crate::generate::typed::element;
use crate::visit::{self, Visit};
use hashbrown::{HashMap, HashSet};
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, Stdio};
use syn::{ImplItem, Item, Type, Visibility};

/// From how many lines on a program has several files.
const LARGE: usize = 1200;

/// How many lines a file has at most, if what it is about can be told apart.
const MOST: usize = 500;

/// With fewer, a file goes to the one that it has most to do with.
const LEAST: usize = 90;

/// From how many files on some share a directory, how many one has at least, and at most.
const MANY: usize = 24;
const FEWEST: usize = 4;
const FULL: usize = 14;

/// How many files name a constant that is none's.
const SHARED: usize = 5;

/// What a program is once it is in several files.
pub struct Apart {
    pub main: String,
    pub support: Option<String>,
    /// The others, by their names without the `.rs`: `ship`, or `ship/cargo` in a directory.
    pub files: Vec<(String, String)>,
}

/// The program in several files, if it is large, and if rustc takes it that way. The directory has the
/// files that the program includes.
pub fn apart(
    directory: &Path,
    main: &str,
    support: Option<&str>,
    externs: &[String],
    longer: &[(String, String)],
    explain: &dyn Fn(&str),
) -> Option<Apart> {
    if main.lines().count() < LARGE {
        return None;
    }
    let file = parsed(main)?;
    let program = Program::new(main, &file)?;
    let homes = program.homes();
    let names = program.directories(&homes, program.file_names(&homes, externs));
    if names.len() < 2 {
        return None;
    }
    let mut unused: HashSet<(String, String)> = HashSet::new();
    let directory = directory.join("src");
    std::fs::create_dir_all(&directory).ok()?;
    // `crate::Error` is elsewhere now.
    let declared = |name: &str| program.declared.get(name).copied();
    let known: Vec<(usize, &str)> = support
        .into_iter()
        .flat_map(|s| {
            s.match_indices("crate::").map(move |(i, _)| (i + "crate::".len(), &s[i + "crate::".len()..]))
        })
        .map(|(i, rest)| {
            (i, rest.split(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or_default())
        })
        .collect();
    let shown: HashSet<&str> =
        known.iter().map(|(_, name)| *name).filter(|n| declared(n).is_some()).collect();
    let support = support.map(|text| {
        let mut edits = Edits::new(text);
        for (place, name) in &known {
            if let Some(file) = declared(name).and_then(|n| homes.iter().position(|h| h.contains(&n)))
                && file > 0
            {
                edits.put(*place..*place, format!("{}::", names[file].replace('/', "::")));
            }
        }
        edits.rendered(&(0..text.len()))
    });
    std::fs::write(directory.join("support.rs"), support.as_deref().unwrap_or_default()).ok()?;
    let mut longer = longer;
    for _ in 0..6 {
        let (main, files) = program.written(&homes, &names, &unused, &shown);
        let mut apart = Apart { main, support: support.clone(), files };
        apart.shorten(longer);
        match unneeded(&directory, &apart, externs)? {
            Ok(more) if more.is_empty() => return Some(formatted(&directory, apart)),
            Ok(more) => unused.extend(more),
            Err(_) if !longer.is_empty() => longer = &[],
            Err(error) => {
                explain(&format!("not in several files: {error}"));
                return None;
            }
        }
    }
    None
}

impl Apart {
    /// Gives constants their names without the class that they were of, where no file that names one
    /// has something else with that name.
    fn shorten(&mut self, longer: &[(String, String)]) {
        let mut texts: Vec<&mut String> =
            std::iter::once(&mut self.main).chain(self.files.iter_mut().map(|f| &mut f.1)).collect();
        let mut known: Vec<HashSet<String>> = Vec::new();
        for text in &texts {
            let mut names = HashSet::new();
            if let Ok(code) = text.parse::<TokenStream>() {
                names_in(code, &mut names);
            }
            known.push(names);
        }
        let mut new: Vec<HashMap<&str, &str>> = vec![HashMap::new(); texts.len()];
        for (long, short) in longer {
            let mut with = (0..texts.len()).filter(|i| known[*i].contains(long)).peekable();
            if with.peek().is_none() || with.clone().any(|i| known[i].contains(short)) {
                continue;
            }
            for i in with.collect::<Vec<_>>() {
                known[i].insert(short.clone());
                new[i].insert(long, short);
            }
        }
        for (text, new) in texts.iter_mut().zip(new).filter(|(_, new)| !new.is_empty()) {
            let is_name = |c: char| c.is_alphanumeric() || c == '_';
            let mut out = String::with_capacity(text.len());
            let mut rest = text.as_str();
            while let Some(start) = rest.find(is_name) {
                let end = rest[start..].find(|c| !is_name(c)).map_or(rest.len(), |n| start + n);
                let word = &rest[start..end];
                out.push_str(&rest[..start]);
                out.push_str(new.get(word).unwrap_or(&word));
                rest = &rest[end..];
            }
            out.push_str(rest);
            **text = out;
        }
    }
}

/// Writes one of the files, and makes the directory that it is in.
pub fn write(directory: &Path, name: &str, text: &str) -> std::io::Result<()> {
    let file = directory.join(format!("{name}.rs"));
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(file, text)
}

/// Takes away the files that a program had: those that its main file names, and those that they name.
pub fn remove(directory: &Path, file: &Path) {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let names =
        |l: &str| Some(l.trim_start_matches("pub ").strip_prefix("mod ")?.strip_suffix(';')?.to_string());
    for name in text.lines().filter_map(names) {
        let file = directory.join(format!("{name}.rs"));
        remove(&directory.join(&name), &file);
        let _ = std::fs::remove_file(file);
    }
    // One with something else in it stays.
    let _ = std::fs::remove_dir(directory);
}

/// The names of files that have much to do with one another, in a directory of the one that the others
/// name the most: `ship/cargo` for `cargo`. The first file is the main one. `by`: which files name each.
fn grouped(mut ties: Vec<BTreeMap<usize, f64>>, by: &[HashSet<usize>], names: Vec<String>) -> Vec<String> {
    let mut groups: Vec<Vec<usize>> = (0..names.len()).map(|n| vec![n]).collect();
    loop {
        let all: Vec<f64> = ties.iter().map(|t| t.values().sum()).collect();
        let mut best: Option<Pair> = None;
        for (a, others) in ties.iter().enumerate().skip(1) {
            for (b, how) in others.iter().filter(|(b, _)| **b > a) {
                let share = how / all[a].min(all[*b]).max(1.0) / (groups[a].len() + groups[*b].len()) as f64;
                let fits = groups[a].len() + groups[*b].len() <= FULL;
                let pair = Pair(share, a, *b);
                if fits && share > 0.02 && best.as_ref().is_none_or(|b| pair > *b) {
                    best = Some(pair);
                }
            }
        }
        let Some(Pair(_, to, from)) = best else { break };
        for (n, how) in std::mem::take(&mut ties[from]) {
            ties[n].remove(&from);
            if n != to {
                *ties[to].entry(n).or_insert(0.0) += how;
                *ties[n].entry(to).or_insert(0.0) += how;
            }
        }
        let moved = std::mem::take(&mut groups[from]);
        groups[to].extend(moved);
    }
    let mut out = names.clone();
    for group in groups.into_iter().skip(1).filter(|g| g.len() >= FEWEST) {
        // One with a plain name says more about all of them.
        let known = |f: &usize| {
            let by = by[*f].iter().filter(|n| group.contains(n)).count();
            by as f64 / (1 + names[*f].matches('_').count()) as f64
        };
        let head = group.iter().max_by(|a, b| known(a).total_cmp(&known(b)).then(b.cmp(a)));
        let head = *head.expect("a group has files");
        let of = &names[head];
        let mut taken: HashSet<String> = HashSet::new();
        for file in group.iter().copied().filter(|f| *f != head) {
            let whole = names[file].as_str();
            let short = whole.strip_prefix(&**of).and_then(|n| n.strip_prefix('_'));
            let short = short.or_else(|| whole.strip_suffix(&**of).and_then(|n| n.strip_suffix('_')));
            let fine = |n: &&str| {
                syn::parse_str::<syn::Ident>(n).is_ok() && !VAGUE.contains(n) && !names.iter().any(|o| o == n)
            };
            let name = short.filter(fine).filter(|n| !taken.contains(*n)).unwrap_or(whole);
            taken.insert(name.to_string());
            out[file] = format!("{of}/{name}");
        }
    }
    out
}

/// The files, which are in the directory, as rustfmt has them.
fn formatted(directory: &Path, mut apart: Apart) -> Apart {
    let main = directory.join("main.rs");
    let done = Command::new("rustfmt").args(crate::STYLE).arg(&main).stdin(Stdio::null()).output();
    if done.is_ok_and(|d| d.status.success()) {
        let support = apart.support.as_mut().map(|text| ("support", text));
        let files = apart.files.iter_mut().map(|(name, text)| (&**name, text));
        for (name, text) in files.chain(support).chain([("main", &mut apart.main)]) {
            if let Ok(new) = std::fs::read_to_string(directory.join(format!("{name}.rs"))) {
                *text = crate::tightened(&new);
            }
        }
    }
    apart
}

/// What rustc says that a file imports for nothing, by the file and the name; or what it has against
/// the program.
fn unneeded(
    directory: &Path,
    apart: &Apart,
    externs: &[String],
) -> Option<Result<Vec<(String, String)>, String>> {
    std::fs::write(directory.join("main.rs"), &apart.main).ok()?;
    for (name, text) in &apart.files {
        write(directory, name, text).ok()?;
    }
    let mut run = Command::new("rustc");
    let size = apart.main.len() + apart.files.iter().map(|(_, text)| text.len()).sum::<usize>();
    crate::oracle::with_threads(&mut run, size);
    if size > crate::oracle::known_bodies::LARGE {
        // Most of it is the same the next time.
        run.arg("-C").arg(format!("incremental={}", directory.join("known").display()));
    }
    let run = run
        .args(externs)
        .args(["--edition", "2024", "--error-format=json", "--emit=metadata", "--out-dir"])
        .arg(directory)
        .arg(directory.join("main.rs"))
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let mut out = Vec::new();
    for line in String::from_utf8_lossy(&run.stderr).lines() {
        let Ok(d) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if d["level"] == "error" {
            return Some(Err(d["rendered"].as_str().unwrap_or_default().to_string()));
        }
        if d["code"]["code"] != "unused_imports" {
            continue;
        }
        for s in d["spans"].as_array().into_iter().flatten().filter(|s| s["is_primary"] == true) {
            let file = Path::new(s["file_name"].as_str()?);
            let file = file.strip_prefix(directory).unwrap_or(file).with_extension("").to_str()?.to_string();
            let text = apart.files.iter().find(|(n, _)| *n == file).map_or(&apart.main, |(_, text)| text);
            let place = |k: &str| s[k].as_u64().map(|n| n as usize);
            let said = text.get(place("byte_start")?..place("byte_end")?)?;
            let leaf = |part: &str| {
                let mut all =
                    part.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty());
                all.next_back().map(str::to_string)
            };
            out.extend(said.split(',').filter_map(leaf).map(|name| (file.clone(), name)));
        }
    }
    Some(Ok(out))
}

/// The names in a part of the program.
#[derive(Default)]
struct Names {
    /// Those that stand for something by themselves.
    own: HashSet<String>,
    /// Those of methods and of what belongs to a type.
    methods: HashSet<String>,
    all: HashSet<String>,
}

impl Names {
    fn add(&mut self, code: TokenStream) {
        let mut before = (' ', ' ');
        let mut tokens = code.into_iter().peekable();
        while let Some(t) = tokens.next() {
            match t {
                TokenTree::Ident(i) => {
                    let name = i.to_string();
                    let called = matches!(tokens.peek(), Some(TokenTree::Group(_) | TokenTree::Punct(_)));
                    if before == (':', ':') || before.1 == '.' && before.0 != '.' {
                        if called {
                            self.methods.insert(name.clone());
                        }
                    } else {
                        self.own.insert(name.clone());
                    }
                    self.all.insert(name);
                    before = (' ', ' ');
                }
                TokenTree::Group(g) => {
                    self.add(g.stream());
                    before = (' ', ' ');
                }
                TokenTree::Punct(p) => before = (before.1, p.as_char()),
                TokenTree::Literal(l) => {
                    // `{name}` in a format.
                    let text = l.to_string();
                    if text.starts_with('"') {
                        for part in text.split('{').skip(1) {
                            let name = part.split(['}', ':', '.']).next().unwrap_or_default();
                            if name.starts_with(|c: char| c.is_alphabetic() || c == '_') {
                                self.all.insert(name.to_string());
                                self.own.insert(name.to_string());
                            }
                        }
                    }
                    before = (' ', ' ');
                }
            }
        }
    }
}

/// What stays together: a type with all that is its own, a function, a constant, or one method of a
/// type that is larger than a file.
struct Unit<'a> {
    /// The parts of the text, and for a method what its `impl` starts with.
    parts: Vec<(At, Option<&'a str>)>,
    lines: usize,
    /// The type, if it is one.
    of: Option<String>,
    /// The function, the method or the constant.
    name: Option<String>,
    /// The type of a method.
    within: Option<String>,
    /// Whether it is a function of a type that makes one, instead of being given one.
    makes: bool,
    names: Names,
    /// The type of the first thing that a function is given, which it is mostly about.
    about: Option<String>,
}

struct Program<'a> {
    text: &'a str,
    file: &'a syn::File,
    units: Vec<Unit<'a>>,
    /// Where the declared names are.
    declared: HashMap<String, usize>,
    /// Where the methods are, by name.
    methods: HashMap<String, Vec<usize>>,
    main: usize,
}

/// The type that a part of the program is of: `Unit` for `UnitId` and `Vec<Unit>`.
fn owner(name: &str, types: &HashSet<String>) -> Option<String> {
    if let Some(of) = name.strip_suffix("Id").filter(|of| types.contains(*of)) {
        return Some(of.to_string());
    }
    types.contains(name).then(|| name.to_string())
}

/// The type of the program that a type is about.
fn within(ty: &Type, types: &HashSet<String>) -> Option<String> {
    match ty {
        Type::Reference(r) => within(&r.elem, types),
        Type::Slice(_) | Type::Array(_) => within(&element(ty)?, types),
        _ => {
            let name = type_name(ty)?;
            owner(&name, types).or_else(|| within(&element(ty)?, types))
        }
    }
}

impl<'a> Program<'a> {
    fn new(text: &'a str, file: &'a syn::File) -> Option<Program<'a>> {
        let types: HashSet<String> = file
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Struct(s) => Some(s.ident.to_string()),
                Item::Enum(e) => Some(e.ident.to_string()),
                Item::Trait(t) => Some(t.ident.to_string()),
                _ => None,
            })
            .collect();
        let lines = |part: &At| text[part.clone()].lines().count();
        // The types with more code than a file has, whose methods are in several ones.
        let mut code: HashMap<String, usize> = HashMap::new();
        for i in &file.items {
            if let Item::Impl(i) = i
                && i.trait_.is_none()
                && let Some(of) = type_name(&i.self_ty)
            {
                *code.entry(of).or_default() += lines(&at(i));
            }
        }
        let spread = |ty: &Type| type_name(ty).is_some_and(|of| code.get(&of).is_some_and(|n| *n > MOST));
        let mut program = Program {
            text,
            file,
            units: Vec::new(),
            declared: HashMap::new(),
            methods: HashMap::new(),
            main: 0,
        };
        let mut of: HashMap<String, usize> = HashMap::new();
        let mut end = 0;
        for i in &file.items {
            let part = end..at(i).end;
            let part =
                part.start + text[part.clone()].len() - text[part.clone()].trim_start().len()..part.end;
            end = part.end;
            let owned = match i {
                Item::Use(_) | Item::Mod(_) => continue,
                Item::Struct(s) => Some(s.ident.to_string()),
                Item::Enum(e) => Some(e.ident.to_string()),
                Item::Trait(t) => Some(t.ident.to_string()),
                Item::Type(t) => owner(&t.ident.to_string(), &types),
                Item::Impl(i) if i.trait_.is_none() && spread(&i.self_ty) => {
                    let mut from = i.brace_token.span.open().byte_range().end;
                    let head = &text[at(&i.impl_token).start..from];
                    for m in &i.items {
                        let part = from..at(m).end;
                        from = part.end;
                        let mut unit = Unit::new(vec![(part.clone(), Some(head))], lines(&part));
                        unit.within = type_name(&i.self_ty);
                        unit.names.add(m.to_token_stream());
                        unit.names.add(i.self_ty.to_token_stream());
                        if let ImplItem::Fn(m) = m {
                            unit.name = Some(m.sig.ident.to_string());
                            unit.about = about(&m.sig, &types);
                            unit.makes = m.sig.receiver().is_none();
                        }
                        program.units.push(unit);
                    }
                    continue;
                }
                Item::Impl(i) => within(&i.self_ty, &types),
                _ => None,
            };
            let mut unit = Unit::new(vec![(part.clone(), None)], lines(&part));
            unit.names.add(i.to_token_stream());
            let name = match i {
                Item::Fn(f) => {
                    unit.about = about(&f.sig, &types);
                    Some(f.sig.ident.to_string())
                }
                Item::Const(c) => Some(c.ident.to_string()),
                Item::Static(s) => Some(s.ident.to_string()),
                Item::Type(t) => Some(t.ident.to_string()),
                Item::Struct(syn::ItemStruct { ident, .. })
                | Item::Enum(syn::ItemEnum { ident, .. })
                | Item::Trait(syn::ItemTrait { ident, .. }) => Some(ident.to_string()),
                Item::Impl(_) => None,
                _ => return None,
            };
            let n = match owned.as_ref().and_then(|o| of.get(o)) {
                Some(n) => {
                    let known = &mut program.units[*n];
                    known.parts.append(&mut unit.parts);
                    known.lines += unit.lines;
                    known.names.own.extend(unit.names.own);
                    known.names.methods.extend(unit.names.methods);
                    known.names.all.extend(unit.names.all);
                    *n
                }
                None => {
                    unit.of.clone_from(&owned);
                    if owned.is_none() {
                        unit.name.clone_from(&name);
                    }
                    program.units.push(unit);
                    let n = program.units.len() - 1;
                    of.extend(owned.map(|o| (o, n)));
                    n
                }
            };
            if name.as_deref() == Some("main") && matches!(i, Item::Fn(_)) {
                program.main = n;
                continue;
            }
            program.declared.extend(name.map(|name| (name, n)));
            let methods: Vec<String> = match i {
                Item::Impl(i) if i.trait_.is_none() => i
                    .items
                    .iter()
                    .filter_map(
                        |m| if let ImplItem::Fn(m) = m { Some(m.sig.ident.to_string()) } else { None },
                    )
                    .collect(),
                Item::Trait(t) => t
                    .items
                    .iter()
                    .filter_map(|m| {
                        if let syn::TraitItem::Fn(m) = m { Some(m.sig.ident.to_string()) } else { None }
                    })
                    .collect(),
                _ => Vec::new(),
            };
            for m in methods {
                program.methods.entry(m).or_default().push(n);
            }
        }
        for (n, u) in program.units.iter().enumerate() {
            if let (Some(name), [(_, Some(_))]) = (&u.name, &u.parts[..]) {
                program.methods.entry(name.clone()).or_default().push(n);
            }
        }
        Some(program)
    }

    /// How much each unit has to do with others.
    fn ties(&self) -> Vec<BTreeMap<usize, f64>> {
        // Sums of such numbers depend on their order, which has to be the same each time.
        let mut used: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
        for (n, u) in self.units.iter().enumerate() {
            let own = u.names.own.iter().filter_map(|name| self.declared.get(name)).copied();
            let methods = u.names.methods.iter().filter_map(|name| self.methods.get(name));
            // One of many with the name says little.
            let methods = methods.filter(|all| all.len() < 3).flatten().copied();
            for other in own.chain(methods).filter(|other| *other != n) {
                used.entry(other).or_default().insert(n);
            }
        }
        let mut ties = vec![BTreeMap::new(); self.units.len()];
        let mut tie = |a: usize, b: usize, how: f64| {
            *ties[a].entry(b).or_insert(0.0) += how;
            *ties[b].entry(a).or_insert(0.0) += how;
        };
        for (n, by) in used {
            let how = 4.0 / by.len() as f64;
            by.into_iter().for_each(|other| tie(n, other, how));
        }
        for (n, u) in self.units.iter().enumerate() {
            if let Some(about) = u.about.as_ref().and_then(|a| self.declared.get(a)).filter(|a| **a != n) {
                tie(n, *about, 3.0);
            }
            // What was written one after the other often belongs together.
            if n > 0 {
                tie(
                    n,
                    n - 1,
                    if u.within.is_some() && u.within == self.units[n - 1].within { 1.5 } else { 0.5 },
                );
            }
        }
        ties
    }

    /// The units that go into one file, for each file.
    fn homes(&self) -> Vec<Vec<usize>> {
        let mut ties = self.ties();
        let mut lines: Vec<usize> = self.units.iter().map(|u| u.lines).collect();
        let mut homes: Vec<Vec<usize>> = (0..self.units.len()).map(|n| vec![n]).collect();
        // A type whose methods are in several files is about all of them, so it goes with none, but with
        // what makes it. If that is little, it is with the main function, which has a file of its own too.
        let mut alone = vec![self.main];
        let spread: HashSet<&String> = self.units.iter().filter_map(|u| u.within.as_ref()).collect();
        let mut spread: Vec<usize> =
            spread.into_iter().filter_map(|of| self.declared.get(of).copied()).collect();
        spread.sort_unstable();
        for of in spread {
            let makes = |u: &Unit| u.makes && u.within == self.units[of].of;
            let all: Vec<usize> =
                (0..self.units.len()).filter(|n| *n == of || makes(&self.units[*n])).collect();
            let to = if self.lines(&all) < LEAST { self.main } else { of };
            for n in all.iter().copied().filter(|n| *n != to) {
                lines[to] += std::mem::take(&mut lines[n]);
                let moved = std::mem::take(&mut homes[n]);
                homes[to].extend(moved);
            }
            alone.extend(all);
        }
        for one in alone {
            for (n, _) in std::mem::take(&mut ties[one]) {
                ties[n].remove(&one);
            }
        }
        let all = |ties: &BTreeMap<usize, f64>| ties.values().sum::<f64>();
        // How much of what the smaller of the two has to do with others is with the other one.
        let share = |ties: &[BTreeMap<usize, f64>], a: usize, b: usize| {
            ties[a].get(&b).map_or(0.0, |how| how / all(&ties[a]).min(all(&ties[b])).max(1.0))
        };
        // First what belongs together, and then what is left over and too small for a file.
        for (most, least, enough) in [(MOST, usize::MAX, 0.12), (MOST + MOST / 2, LEAST, 0.0)] {
            let fits = |lines: &[usize], a: usize, b: usize| {
                lines[a] > 0 && lines[b] > 0 && lines[a] + lines[b] <= most && lines[a].min(lines[b]) < least
            };
            let mut queue: std::collections::BinaryHeap<Pair> = std::collections::BinaryHeap::new();
            for a in 0..ties.len() {
                for b in ties[a].keys().copied().filter(|b| *b > a && fits(&lines, a, *b)) {
                    queue.push(Pair(share(&ties, a, b), a, b));
                }
            }
            while let Some(Pair(how, a, b)) = queue.pop() {
                if !fits(&lines, a, b) || how <= enough {
                    continue;
                }
                let now = share(&ties, a, b);
                if (now - how).abs() > 1e-9 {
                    queue.push(Pair(now, a, b));
                    continue;
                }
                let (to, from) = if lines[a] >= lines[b] { (a, b) } else { (b, a) };
                for (n, how) in std::mem::take(&mut ties[from]) {
                    ties[n].remove(&from);
                    if n != to {
                        *ties[to].entry(n).or_insert(0.0) += how;
                        *ties[n].entry(to).or_insert(0.0) += how;
                    }
                }
                lines[to] += std::mem::take(&mut lines[from]);
                let moved = std::mem::take(&mut homes[from]);
                homes[to].extend(moved);
                for n in ties[to].keys().copied().filter(|n| fits(&lines, to, *n)) {
                    queue.push(Pair(share(&ties, to, n), to.min(n), to.max(n)));
                }
            }
        }
        self.share_constants(&mut homes);
        homes.retain(|h| !h.is_empty());
        homes.iter_mut().for_each(|h| h.sort_unstable());
        homes.sort_by_key(|h| (!h.contains(&self.main), h[0]));
        homes
    }

    /// Puts a constant that many files name, and none much more than the others, with the main function,
    /// so that it is `crate::PAGE_SIZE` in all of them.
    fn share_constants(&self, homes: &mut [Vec<usize>]) {
        let mut home = vec![0; self.units.len()];
        for (i, h) in homes.iter().enumerate() {
            h.iter().for_each(|n| home[*n] = i);
        }
        let mut by: BTreeMap<usize, BTreeMap<usize, usize>> = BTreeMap::new();
        for (n, u) in self.units.iter().enumerate() {
            for other in u.names.own.iter().filter_map(|name| self.declared.get(name)) {
                *by.entry(*other).or_default().entry(home[n]).or_default() += 1;
            }
        }
        let main = home[self.main];
        for (n, by) in by {
            let is_constant = |name: &String| !name.contains(|c: char| c.is_lowercase());
            if home[n] != main
                && self.units[n].name.as_ref().is_some_and(is_constant)
                && by.len() >= SHARED
                && by.values().max().is_some_and(|most| most * 2 < by.values().sum())
            {
                homes[home[n]].retain(|other| *other != n);
                homes[main].push(n);
            }
        }
    }

    /// The names of the files, with the directories that they are in if there are many.
    fn directories(&self, homes: &[Vec<usize>], names: Vec<String>) -> Vec<String> {
        if names.len() <= MANY {
            return names;
        }
        let mut home = vec![0; self.units.len()];
        for (i, h) in homes.iter().enumerate() {
            h.iter().for_each(|n| home[*n] = i);
        }
        let mut ties: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); names.len()];
        for (n, others) in self.ties().into_iter().enumerate() {
            for (other, how) in others {
                let (a, b) = (home[n], home[other]);
                if a != b && a > 0 && b > 0 {
                    *ties[a].entry(b).or_insert(0.0) += how;
                }
            }
        }
        let mut by: Vec<HashSet<usize>> = vec![HashSet::new(); names.len()];
        for (n, u) in self.units.iter().enumerate() {
            let own = u.names.own.iter().filter_map(|name| self.declared.get(name));
            own.for_each(|other| _ = by[home[*other]].insert(home[n]));
        }
        grouped(ties, &by, names)
    }

    /// What the files are called. The first one is `main`.
    fn file_names(&self, homes: &[Vec<usize>], externs: &[String]) -> Vec<String> {
        let words = |name: &str| -> Vec<String> { called(name).split('_').map(str::to_string).collect() };
        // How many types have a word in their name: one that most of them have says little.
        let mut common: HashMap<String, usize> = HashMap::new();
        for u in &self.units {
            let name = u.of.as_ref().or(u.name.as_ref());
            let all: HashSet<String> = name.into_iter().flat_map(|n| words(n)).collect();
            all.into_iter().for_each(|w| *common.entry(w).or_default() += 1);
        }
        let mut taken: HashSet<String> =
            ["std", "core", "alloc", "support", "main", "test"].iter().map(ToString::to_string).collect();
        taken.extend(externs.iter().filter_map(|e| e.split_once('=')).map(|(name, _)| name.to_string()));
        let mut out = Vec::new();
        for (i, home) in homes.iter().enumerate() {
            if i == 0 {
                out.push("main".to_string());
                continue;
            }
            let units = || home.iter().map(|n| &self.units[*n]);
            let mut types: Vec<(&String, usize)> =
                units().filter_map(|u| Some((u.of.as_ref()?, u.lines))).collect();
            types.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
            let functions: Vec<(&String, usize)> = units()
                .filter(|u| u.of.is_none())
                .filter_map(|u| Some((u.name.as_ref()?, u.lines)))
                .collect();
            let shared = |all: &[(&String, usize)], enough: f64| -> Option<String> {
                let whole: usize = all.iter().map(|(_, n)| n).sum();
                let mut by_word: HashMap<String, usize> = HashMap::new();
                for (name, lines) in all {
                    let each: HashSet<String> =
                        words(name).into_iter().filter(|w| w.len() > 2 && !VAGUE.contains(&&**w)).collect();
                    each.into_iter().for_each(|w| *by_word.entry(w).or_default() += lines);
                }
                let mut best: Vec<(f64, String)> = by_word
                    .into_iter()
                    .filter(|(_, n)| *n as f64 >= enough * whole as f64)
                    .map(|(w, n)| (n as f64 / (common[&w] as f64).sqrt(), w))
                    .collect();
                best.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                best.into_iter().next().map(|(_, w)| w)
            };
            let about: usize = types.iter().map(|(_, n)| n).sum();
            let mut ways: Vec<String> = Vec::new();
            if types.len() > 1 {
                ways.extend(shared(&types, 0.6));
            }
            if about * 4 >= self.lines(home) {
                ways.extend(types.first().map(|(of, _)| called(of)));
            }
            ways.extend(shared(&functions, 0.4));
            ways.extend(types.iter().map(|(of, _)| called(of)));
            let mut largest = functions.clone();
            largest.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
            ways.extend(largest.iter().map(|(name, _)| called(&name.to_lowercase())));
            let fine = |w: &String| !taken.contains(w) && syn::parse_str::<syn::Ident>(w).is_ok();
            let clear = ways.iter().find(|w| fine(w) && !VAGUE.contains(&&***w));
            let name = clear.or_else(|| ways.iter().find(|w| fine(w))).cloned();
            let name = name.unwrap_or_else(|| {
                let base = ways.first().cloned().unwrap_or_else(|| "part".to_string());
                (2..)
                    .map(|n| format!("{base}_{n}"))
                    .find(|w| !taken.contains(w))
                    .expect("some number is free")
            });
            taken.insert(name.clone());
            out.push(name);
        }
        out
    }

    fn lines(&self, home: &[usize]) -> usize {
        home.iter().map(|n| self.units[*n].lines).sum()
    }

    /// The main file and the others. `unused` are the imports that are not needed, and `shown` what the
    /// support library names.
    fn written(
        &self,
        homes: &[Vec<usize>],
        files: &[String],
        unused: &HashSet<(String, String)>,
        shown: &HashSet<&str>,
    ) -> (String, Vec<(String, String)>) {
        let mut home = vec![0; self.units.len()];
        for (i, h) in homes.iter().enumerate() {
            h.iter().for_each(|n| home[*n] = i);
        }
        // Who names what, by file.
        let mut named: HashMap<&str, HashSet<usize>> = HashMap::new();
        for (n, u) in self.units.iter().enumerate() {
            u.names.all.iter().for_each(|name| _ = named.entry(name).or_default().insert(home[n]));
        }
        let elsewhere = |name: &str, here: usize| {
            shown.contains(name) || named.get(name).is_some_and(|files| files.iter().any(|f| *f != here))
        };
        let mut edits = Edits::new(self.text);
        self.open(&mut edits, &home, &elsewhere);
        self.lead(&mut edits, &home, files);
        let outer = self.imports();
        let mut texts = Vec::new();
        for (i, h) in homes.iter().enumerate() {
            let mut own: HashSet<&String> = HashSet::new();
            let mut methods: HashSet<&String> = HashSet::new();
            for n in h {
                own.extend(&self.units[*n].names.own);
                methods.extend(&self.units[*n].names.methods);
            }
            let wanted = |name: &str| !unused.contains(&(files[i].clone(), name.to_string()));
            // What it needs of the other files.
            let mut from: HashMap<usize, Vec<&String>> = HashMap::new();
            for name in &own {
                if let Some(n) = self.declared.get(*name).filter(|n| home[**n] != i && wanted(name)) {
                    from.entry(home[*n]).or_default().push(name);
                }
            }
            for item in &self.file.items {
                if let Item::Trait(t) = item
                    && let Some((name, n)) = self.declared.get_key_value(&t.ident.to_string())
                    && home[*n] != i
                    && !own.contains(name)
                    && wanted(name)
                    && t.items.iter().any(
                        |m| matches!(m, syn::TraitItem::Fn(m) if methods.contains(&m.sig.ident.to_string())),
                    )
                {
                    from.entry(home[*n]).or_default().push(name);
                }
            }
            // By the path that they have in common.
            let mut uses: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for (path, ..) in
                outer.iter().filter(|(_, name, methods)| (*methods || own.contains(name)) && wanted(name))
            {
                let (of, name) = path.rsplit_once("::").unwrap_or(("", path));
                let of = if i == 0 { of.trim_start_matches("crate::") } else { of };
                uses.entry(of.to_string()).or_default().insert(name.to_string());
            }
            for (f, names) in from {
                let of = path(files, f);
                let of = if i == 0 { of.trim_start_matches("crate::") } else { &of };
                uses.entry(of.to_string()).or_default().extend(names.into_iter().cloned());
            }
            let mut text = String::new();
            for (of, names) in uses {
                match &names.iter().map(String::as_str).collect::<Vec<_>>()[..] {
                    names if of.is_empty() => {
                        names.iter().for_each(|n| text.push_str(&format!("use {n};\n")))
                    }
                    // The library's modules stand by themselves.
                    names if names.len() == 1 || of == "std" => {
                        names.iter().for_each(|n| text.push_str(&format!("use {of}::{n};\n")));
                    }
                    names => text.push_str(&format!("use {of}::{{{}}};\n", names.join(", "))),
                }
            }
            text.push('\n');
            // Constants come first and then the types, each with what is its own.
            let place = |n: &usize| match &self.units[*n] {
                Unit { of: Some(_), .. } => (1, *n),
                Unit { within: Some(of), .. } => {
                    let of = self.declared.get(of).filter(|of| home[**of] == i);
                    of.map_or((2, 0), |of| (1, *of))
                }
                Unit { name: Some(name), .. } if name.chars().all(|c| !c.is_lowercase()) => (0, 0),
                _ => (3, 0),
            };
            let mut h = h.clone();
            h.sort_by_key(|n| (place(n), self.units[*n].within.is_some(), *n));
            let mut inside = None;
            for (part, head) in h.iter().flat_map(|n| &self.units[*n].parts) {
                if inside.is_some() {
                    text.push_str(if inside == *head { "\n" } else { "}\n\n" });
                }
                if inside != *head {
                    head.iter().for_each(|head| text.push_str(&format!("{head}\n")));
                }
                inside = *head;
                text.push_str(edits.rendered(part).trim_start_matches('\n'));
                text.push_str(if inside.is_some() { "\n" } else { "\n\n" });
            }
            if inside.is_some() {
                text.push_str("}\n");
            }
            texts.push((files[i].clone(), text));
        }
        let (_, main) = texts.remove(0);
        texts.sort();
        let mut inside: BTreeMap<String, String> = BTreeMap::new();
        for (name, _) in &texts {
            if let Some((directory, name)) = name.split_once('/') {
                inside.entry(directory.to_string()).or_default().push_str(&format!("pub mod {name};\n"));
            }
        }
        for (name, text) in &mut texts {
            if let Some(mods) = inside.get(name) {
                *text = format!("{mods}\n{text}");
            }
            // What is beside the program's code is one more directory away.
            if name.contains('/') {
                for how in ["include_str!(\"", "include_bytes!(\""] {
                    *text = text.replace(&format!("{how}../"), &format!("{how}../../"));
                }
            }
        }
        let own = texts.iter().filter(|(name, _)| !name.contains('/'));
        let mut mods: Vec<String> = own.map(|(name, _)| format!("mod {name};\n")).collect();
        if self.file.items.iter().any(|i| matches!(i, Item::Mod(m) if m.ident == "support")) {
            mods.push("mod support;\n".to_string());
        }
        mods.sort();
        (format!("{}\n{main}", mods.concat()), texts)
    }

    /// Says `pub` before what other files name.
    fn open(&self, edits: &mut Edits, home: &[usize], elsewhere: &dyn Fn(&str, usize) -> bool) {
        let mut show = |vis: &Visibility, place: usize, name: &str, here: usize| {
            // A type can be that of something that another file does not say the type of.
            if matches!(vis, Visibility::Inherited) && (name.is_empty() || elsewhere(name, here)) {
                edits.put(place..place, "pub ");
            }
        };
        let by_part: HashMap<usize, usize> = self
            .units
            .iter()
            .enumerate()
            .flat_map(|(n, u)| u.parts.iter().map(move |(part, _)| (part.end, n)))
            .collect();
        let filled = self.filled(&by_part, home);
        for i in &self.file.items {
            if let Item::Impl(i) = i {
                let whole = by_part.get(&at(i).end).copied();
                for m in i.items.iter().filter(|_| i.trait_.is_none()) {
                    let Some(n) = whole.or_else(|| by_part.get(&at(m).end).copied()) else { continue };
                    match m {
                        ImplItem::Fn(m) => show(&m.vis, at(&m.sig).start, &m.sig.ident.to_string(), home[n]),
                        ImplItem::Const(c) => {
                            show(&c.vis, at(&c.const_token).start, &c.ident.to_string(), home[n]);
                        }
                        _ => {}
                    }
                }
                continue;
            }
            let Some(here) = by_part.get(&at(i).end).map(|n| home[*n]) else { continue };
            match i {
                Item::Struct(s) => {
                    show(&s.vis, at(&s.struct_token).start, "", here);
                    let all = filled.iter().any(|(of, place)| s.ident == *of && *place != here);
                    for f in &s.fields {
                        match &f.ident {
                            Some(field) if all => show(&f.vis, at(field).start, "", here),
                            Some(field) => show(&f.vis, at(field).start, &field.to_string(), here),
                            None => show(&f.vis, at(&f.ty).start, "", here),
                        }
                    }
                }
                Item::Enum(e) => show(&e.vis, at(&e.enum_token).start, "", here),
                Item::Trait(t) => show(&t.vis, at(&t.trait_token).start, "", here),
                Item::Type(t) => show(&t.vis, at(&t.type_token).start, "", here),
                Item::Const(c) => show(&c.vis, at(&c.const_token).start, &c.ident.to_string(), here),
                Item::Static(s) => show(&s.vis, at(&s.static_token).start, &s.ident.to_string(), here),
                Item::Fn(f) => show(&f.vis, at(&f.sig).start, &f.sig.ident.to_string(), here),
                _ => {}
            }
        }
    }

    /// The types of which a literal takes the rest from another object, which needs all of the fields,
    /// and the files that have one: `Ship { size: 3, ..Default::default() }`.
    fn filled(&self, by_part: &HashMap<usize, usize>, home: &[usize]) -> HashSet<(String, usize)> {
        struct Literals {
            own: Option<String>,
            found: Vec<String>,
        }
        impl<'a> Visit<'a> for Literals {
            fn visit_expr_struct(&mut self, e: &'a syn::ExprStruct) {
                if e.rest.is_some()
                    && let Some(last) = e.path.segments.last()
                {
                    let own = self.own.clone().filter(|_| last.ident == "Self");
                    self.found.push(own.unwrap_or_else(|| last.ident.to_string()));
                }
                visit::visit_expr_struct(self, e);
            }
        }
        let mut out = HashSet::new();
        for i in &self.file.items {
            let mut look = Literals { own: None, found: Vec::new() };
            let whole = by_part.get(&at(i).end).copied();
            let Item::Impl(of) = i else {
                look.visit_item(i);
                out.extend(
                    whole
                        .into_iter()
                        .flat_map(|n| look.found.drain(..).map(move |t| (t, home[n])).collect::<Vec<_>>()),
                );
                continue;
            };
            look.own = type_name(&of.self_ty);
            for m in &of.items {
                look.visit_impl_item(m);
                let here = whole.or_else(|| by_part.get(&at(m).end).copied()).map(|n| home[n]);
                out.extend(look.found.drain(..).filter_map(|t| Some((t, here?))));
            }
        }
        out
    }

    /// Has the paths lead from one file to another: `crate::rows::integer(..)` for `self::integer(..)`.
    fn lead(&self, edits: &mut Edits, home: &[usize], files: &[String]) {
        fn go(code: TokenStream, found: &mut Vec<(At, String, Option<String>)>) {
            let tokens: Vec<TokenTree> = code.into_iter().collect();
            for (i, t) in tokens.iter().enumerate() {
                match t {
                    TokenTree::Group(g) => go(g.stream(), found),
                    TokenTree::Ident(id) if *id == "self" || *id == "support" => {
                        let colon = |n: usize| matches!(tokens.get(n), Some(TokenTree::Punct(p)) if p.as_char() == ':');
                        let after = i > 1 && colon(i - 1) && colon(i - 2);
                        if colon(i + 1) && colon(i + 2) && !after {
                            let next = tokens.get(i + 3).map(ToString::to_string);
                            found.push((id.span().byte_range(), id.to_string(), next));
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut found = Vec::new();
        for i in self.file.items.iter().filter(|i| !matches!(i, Item::Use(_))) {
            go(i.to_token_stream(), &mut found);
        }
        for (part, what, next) in found {
            let within = |u: &Unit| u.parts.iter().any(|(p, _)| p.start <= part.start && part.end <= p.end);
            let Some(here) = self.units.iter().position(within).map(|n| home[n]) else { continue };
            if what == "support" {
                edits.put(part, "crate::support");
            } else if let Some(there) = next.and_then(|n| self.declared.get(&n)).map(|n| home[*n])
                && there != here
            {
                edits.put(part, path(files, there));
            }
        }
    }

    /// What the program imports: the path, the name that it has then, and whether it may be there for
    /// its methods alone.
    fn imports(&self) -> Vec<(String, String, bool)> {
        fn leaves(path: &str, tree: &syn::UseTree, out: &mut Vec<(String, String, bool)>) {
            let on = |name: &syn::Ident| {
                if path.is_empty() { name.to_string() } else { format!("{path}::{name}") }
            };
            match tree {
                syn::UseTree::Path(p) => leaves(&on(&p.ident), &p.tree, out),
                syn::UseTree::Name(n) if n.ident == "self" => {
                    let name = path.rsplit("::").next().unwrap_or(path).to_string();
                    out.push((path.to_string(), name, false));
                }
                syn::UseTree::Name(n) => {
                    let name = n.ident.to_string();
                    let methods = METHODS.contains(&&*name);
                    out.push((on(&n.ident), name, methods));
                }
                syn::UseTree::Rename(r) => {
                    let new = r.rename.to_string();
                    out.push((format!("{} as {new}", on(&r.ident)), new.clone(), new == "_"));
                }
                syn::UseTree::Group(g) => g.items.iter().for_each(|t| leaves(path, t, out)),
                syn::UseTree::Glob(_) => out.push((format!("{path}::*"), "*".to_string(), true)),
            }
        }
        let mut out = Vec::new();
        for i in &self.file.items {
            if let Item::Use(u) = i {
                leaves("", &u.tree, &mut out);
            }
        }
        for (path, ..) in &mut out {
            if path.starts_with("support::") {
                *path = format!("crate::{path}");
            }
        }
        out
    }
}

/// Words that do not tell what a file is about.
const VAGUE: [&str; 33] = [
    "new", "get", "set", "has", "is", "next", "default", "call", "make", "with", "from", "for", "and", "add",
    "data", "instance", "host", "start", "all", "left", "right", "name", "kind", "index", "count", "none",
    "not", "can", "may", "must", "other", "value", "step",
];

/// Traits of the library, and of the support library, whose methods a program calls without naming them.
const METHODS: [&str; 13] = [
    "HashCode",
    "Write",
    "Read",
    "BufRead",
    "Seek",
    "FromStr",
    "Hash",
    "Hasher",
    "BuildHasher",
    "Itertools",
    "IteratorRandom",
    "Any",
    "SliceRandom",
];

impl<'a> Unit<'a> {
    fn new(parts: Vec<(At, Option<&'a str>)>, lines: usize) -> Unit<'a> {
        Unit {
            parts,
            lines: lines.max(1),
            of: None,
            name: None,
            within: None,
            makes: false,
            names: Names::default(),
            about: None,
        }
    }
}

/// How the program calls one of its files, of which the first is the main one.
fn path(files: &[String], file: usize) -> String {
    if file == 0 { "crate".to_string() } else { format!("crate::{}", files[file].replace('/', "::")) }
}

/// What a file about something with this name is called: `dasher` for `AnonymousDasher3`.
fn called(name: &str) -> String {
    let name = snake(name);
    let plain = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
    let plain = plain.strip_prefix("anonymous_").unwrap_or(plain);
    if plain.is_empty() { name } else { plain.to_string() }
}

fn about(sig: &syn::Signature, types: &HashSet<String>) -> Option<String> {
    let given = sig.inputs.iter().find_map(|i| if let syn::FnArg::Typed(t) = i { Some(&t.ty) } else { None });
    within(given?, types)
}

/// Two that could go together, and how much speaks for it.
struct Pair(f64, usize, usize);

impl PartialEq for Pair {
    fn eq(&self, other: &Pair) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Pair {}

impl PartialOrd for Pair {
    fn partial_cmp(&self, other: &Pair) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Pair {
    fn cmp(&self, other: &Pair) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0).then_with(|| (other.1, other.2).cmp(&(self.1, self.2)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program about three things, with a world that has the methods of all.
    fn program() -> String {
        let subjects = ["ship", "price", "crew"];
        let mut text = String::from("const DEEPEST: i32 = 9;\n\nstruct World {\n    depth: i32,\n}\n\n");
        for of in ["Ship", "Price", "Crew"] {
            text.push_str(&format!(
                "#[derive(Default)]\nstruct {of} {{\n    size: i32,\n    mass: i32,\n}}\n\n"
            ));
        }
        text.push_str("impl World {\n");
        for (what, of) in subjects.into_iter().zip(["Ship", "Price", "Crew"]) {
            for i in 0..24 {
                let next = match i {
                    0 => format!("{what}.size"),
                    _ => format!("self.{what}_{}({what})", i - 1),
                };
                let more = "        let sum = sum * 3 + self.depth;\n".repeat(14);
                text.push_str(&format!(
                    "    fn {what}_{i}(&self, {what}: &{of}) -> i32 {{\n        let sum = {next} % DEEPEST;\n"
                ));
                text.push_str(&format!("{more}        sum\n    }}\n\n"));
            }
        }
        text.push_str("}\n\nfn main() {\n    let world = World { depth: 4 };\n");
        text.push_str(
            "    let price = Price { size: 2, mass: 0 };\n    let all = world.ship_23(&Ship { size: 1, ..Default::default() }) + world.price_23(&price);\n",
        );
        text.push_str("    println!(\"{}\", all + world.crew_23(&Crew { size: 3, mass: 1 }));\n}\n");
        text
    }

    #[test]
    fn a_large_program_has_a_file_for_each_subject() {
        let directory = std::env::temp_dir().join(format!("central-files-test-{}", std::process::id()));
        let text = program();
        assert!(text.lines().count() > LARGE);
        let told = std::cell::RefCell::new(String::new());
        let apart = apart(&directory, &text, None, &[], &[], &|what| told.borrow_mut().push_str(what));
        let _ = std::fs::remove_dir_all(&directory);
        let Some(apart) = apart else { panic!("{}", told.borrow()) };
        let file = |name: &str| {
            let found = apart.files.iter().find(|(n, _)| n == name);
            &found
                .unwrap_or_else(|| {
                    panic!("no {name} in {:?}", apart.files.iter().map(|f| &f.0).collect::<Vec<_>>())
                })
                .1
        };
        assert!(
            file("ship").contains("pub struct Ship {\n    pub size: i32,\n    pub mass: i32,\n}"),
            "{}",
            file("ship")
        );
        assert!(file("ship").contains("impl World {\n    fn ship_0(&self, ship: &Ship)"), "{}", file("ship"));
        assert!(!file("ship").contains("Price"), "{}", file("ship"));
        assert!(!file("price").contains("Ship"), "{}", file("price"));
        for part in ["mod price;", "struct World {", "fn main() {"] {
            assert!(apart.main.contains(part), "{part} is not in {}", apart.main);
        }
        assert!(apart.files.iter().all(|(_, text)| text.lines().count() <= MOST + MOST / 2));
    }

    #[test]
    fn files_that_belong_together_share_a_directory() {
        let names = ["main", "ship", "ship_cargo", "sail", "price", "crew"].map(str::to_string).to_vec();
        let mut ties = vec![BTreeMap::new(); 6];
        for (a, b, how) in [(1, 5, 4.0), (1, 2, 4.0), (1, 3, 3.0), (2, 3, 1.0), (3, 4, 0.05), (4, 0, 5.0)] {
            ties[a].insert(b, how);
            ties[b].insert(a, how);
        }
        let by = [vec![], vec![2, 3], vec![1], vec![1], vec![0], vec![1]].map(|b| b.into_iter().collect());
        assert_eq!(
            grouped(ties, &by, names),
            ["main", "ship", "ship/cargo", "ship/sail", "price", "ship/crew"]
        );
    }

    #[test]
    fn a_small_program_has_one_file() {
        assert!(apart(Path::new("nowhere"), "fn main() {}\n", None, &[], &[], &|_| ()).is_none());
    }

    #[test]
    fn a_constant_of_many_files_is_with_the_main_function() {
        let mut text = String::from("const PAGE: i32 = 50;\nconst HELD: i32 = 9;\n");
        for i in 0..6 {
            text.push_str(&format!("fn step_{i}() -> i32 {{\n    PAGE\n}}\n"));
        }
        text.push_str("fn hold() -> i32 {\n    HELD\n}\nfn main() {\n    hold();\n}\n");
        let file = parsed(&text).expect("it is Rust");
        let program = Program::new(&text, &file).expect("it has a main function");
        let main = program.main;
        // Both constants are in the file of the first function.
        let mut homes: Vec<Vec<usize>> = vec![vec![main], vec![0, 1, 2]];
        homes.extend((3..main).map(|n| vec![n]));
        program.share_constants(&mut homes);
        assert_eq!((&homes[0], &homes[1]), (&vec![main, 0], &vec![1, 2]));
    }

    #[test]
    fn a_constant_has_its_short_name_where_no_other_has_it() {
        let file = |name: &str, text: &str| (name.to_string(), text.to_string());
        let mut apart = Apart {
            main: "const STEP: i32 = 1;\n".into(),
            support: None,
            files: vec![
                file("ship", "const STEP_SHIP: i32 = 2;\nfn a() -> i32 {\n    STEP_SHIP\n}\n"),
                file("crew", "use crate::STEP;\nconst STEP_CREW: i32 = 3;\n"),
            ],
        };
        let longer = ["SHIP", "CREW"].map(|c| (format!("STEP_{c}"), "STEP".to_string()));
        apart.shorten(&longer);
        assert_eq!(apart.files[0].1, "const STEP: i32 = 2;\nfn a() -> i32 {\n    STEP\n}\n");
        assert_eq!(apart.files[1].1, "use crate::STEP;\nconst STEP_CREW: i32 = 3;\n");
    }
}
