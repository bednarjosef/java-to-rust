//! Translates the repository's Java programs, runs them, and compares with Java, by
//! `scripts/central-check.py`, whose cache makes what has not changed cost almost nothing.
//!
//! Of the sets in [`WHOLE`] every program has to do as Java does, but those in
//! `programs/not-yet.txt`, each with what stands in its way. Of `corpus/features`, which tests the
//! other translator's whole reach, those in `programs/features.txt` have to. Where a program of
//! the first list passes, the test fails until the list says so: `CENTRAL_LISTS=write` runs every
//! program and writes both lists. It takes no program out of those that have to pass.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const WHOLE: [&str; 4] = ["targets", "programs", "projects", "benchmarks"];
const NOT_YET: &str = include_str!("programs/not-yet.txt");
const FEATURES: &str = include_str!("programs/features.txt");

/// What became of each program: what kind of result, and the reason if it does not pass.
type Results = BTreeMap<String, (String, String)>;

#[test]
fn programs_do_as_java_does() {
    let writes = std::env::var("CENTRAL_LISTS").is_ok_and(|v| v == "write");
    let mut known: BTreeMap<&str, &str> =
        lines(NOT_YET).map(|l| l.split_once(": ").expect("a program and a reason")).collect();
    let mut wrong = Vec::new();
    let mut passing = Vec::new();
    let mut failing = Vec::new();
    for set in WHOLE {
        for (name, (kind, reason)) in check(set, &[set.to_string()]) {
            let name = format!("{set}/{name}");
            match (kind == "PASS", known.remove(&name[..]).is_some()) {
                (true, true) => passing.push(name),
                (true, false) => {}
                (false, was) => {
                    if !was {
                        wrong.push(format!("{name}: {kind} {reason}"));
                    }
                    failing.push(format!("{name}: {reason}"));
                }
            }
        }
    }
    let listed: BTreeSet<&str> = lines(FEATURES).collect();
    let chosen: Vec<String> = listed.iter().map(|n| format!("features/{n}")).collect();
    let results = check("features", if writes { &[] } else { &chosen });
    for name in &listed {
        match results.get(*name) {
            Some((kind, _)) if kind == "PASS" => {}
            Some((kind, reason)) => wrong.push(format!("features/{name}: {kind} {reason}")),
            None => wrong.push(format!("features/{name}: there is no such program")),
        }
    }
    if writes {
        let lists = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/programs");
        let features: BTreeSet<&str> = results
            .iter()
            .filter(|(_, (kind, _))| kind == "PASS")
            .map(|(name, _)| &name[..])
            .chain(listed.iter().copied())
            .collect();
        write(&lists.join("features.txt"), FEATURES, features.into_iter());
        write(&lists.join("not-yet.txt"), NOT_YET, failing.iter().map(|l| &l[..]));
    } else {
        wrong.extend(passing.iter().map(|n| format!("{n} passes: take it out of not-yet.txt")));
        wrong.extend(known.keys().map(|n| format!("{n} is in not-yet.txt, but is no program")));
    }
    assert!(wrong.is_empty(), "\n{}\n", wrong.join("\n"));
}

/// The entries of a list, without the comment that it starts with.
fn lines(list: &str) -> impl Iterator<Item = &str> {
    list.lines().filter(|l| !l.is_empty() && !l.starts_with('#'))
}

fn write<'a>(file: &Path, before: &str, entries: impl Iterator<Item = &'a str>) {
    let mut text: String =
        before.lines().take_while(|l| l.starts_with('#')).map(|l| format!("{l}\n")).collect();
    entries.for_each(|e| text.push_str(&format!("{e}\n")));
    std::fs::write(file, text).expect("the list is writable");
}

/// The results of the programs of one set; without names, of all of them.
fn check(set: &str, names: &[String]) -> Results {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let report = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{set}.json"));
    let _ = std::fs::remove_file(&report);
    let mut script = Command::new("python3");
    script.arg(root.join("scripts/central-check.py")).arg("--central").arg(env!("CARGO_BIN_EXE_central"));
    script.arg("--report").arg(&report);
    if let Some(cache) = std::env::var_os("CHECK_CACHE") {
        script.env("CENTRAL_CACHE", PathBuf::from(cache).join("central"));
    }
    if std::env::var_os("CHECK_FRESH").is_some() {
        script.arg("--again");
    }
    if let Ok(threads) = std::env::var("CORPUS_THREADS") {
        script.args(["-j", &threads]);
    }
    if names.is_empty() {
        script.arg(set)
    } else {
        script.args(names)
    };
    let output = script.output().expect("python3 runs the check");
    let Ok(text) = std::fs::read_to_string(&report) else {
        panic!("the check of {set} failed:\n{}", String::from_utf8_lossy(&output.stderr));
    };
    serde_json::from_str(&text).expect("the report is JSON")
}
