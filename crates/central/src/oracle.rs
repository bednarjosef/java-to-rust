//! Has rustc check the program. The generator writes each place in its leanest form, without
//! proving that the borrow checker takes it; where it does not, the marks in the text say which
//! decisions are near the complaint, and the cheapest of them moves to its next form. Every form
//! means the same, so what rustc accepts in the end is right whichever way it got there.

use crate::generate::{Gen, Written};
use crate::infer::Facts;
use crate::ir::{Overflow, Program};
use crate::plan::{Decisions, Repair};
use crate::specialize::Closed;
use crate::{Options, Output, support};
use serde_json::Value;
use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;

/// More rounds than any program needs; each moves some decision, and there are finitely many.
const ROUNDS: usize = 400;

pub fn settle(
    program: &Program,
    closed: &Closed,
    facts: &Facts,
    options: &Options,
) -> Result<Output, String> {
    let mut repairs: HashSet<Repair> = HashSet::new();
    let checker = Checker::new()?;
    let output = |main: String, support: Option<String>| Output {
        name: crate_name(&program.entry.0),
        main,
        support,
        overflow_checks: program.overflow == Overflow::Trap,
    };
    for round in 0..ROUNDS {
        let mut decisions = Decisions { repairs: repairs.clone(), ..Decisions::default() };
        let written = write(program, closed, facts, &mut decisions)?;
        repairs = decisions.repairs;
        let support = support::text(&written.helpers, &written.main);
        if options.unchecked {
            return Ok(output(format(&without_marks(&written.main)), support));
        }
        let (errors, fixes) = checker.check(&written.main, support.as_deref())?;
        if options.explain {
            eprintln!("round {round}: {} errors from rustc", errors.len());
        }
        if errors.is_empty() {
            let main = apply(&written.main, fixes);
            return Ok(output(format(&without_marks(&main)), support));
        }
        let mut moved = false;
        let before = repairs.clone();
        for e in &errors {
            // One declaration without a type can be behind several complaints.
            if let Some(r) = remedy(&written, e, if e.vague { &before } else { &repairs }) {
                if options.explain {
                    eprintln!("  {} -> {r:?}", e.message.lines().next().unwrap_or(""));
                }
                repairs.insert(r);
                moved = true;
            } else if options.explain {
                eprintln!("  {}\n    no remedy", e.message.lines().next().unwrap_or(""));
            }
        }
        if !moved {
            let kept = std::env::temp_dir().join("central-refused.rs");
            let _ = std::fs::write(&kept, &written.main);
            let texts: Vec<&str> = errors.iter().take(5).map(|e| e.rendered.as_str()).collect();
            return Err(format!(
                "rustc refuses what was written ({}):\n{}",
                kept.display(),
                texts.join("\n")
            ));
        }
    }
    Err("the decisions about the program do not settle".into())
}

/// Writes the program until writing it changes none of the decisions it is written by.
fn write(
    program: &Program,
    closed: &Closed,
    facts: &Facts,
    decisions: &mut Decisions,
) -> Result<Written, String> {
    for _ in 0..ROUNDS {
        let written = Gen::new(closed, facts, decisions, &program.language).finish();
        if !decisions.changed {
            return written;
        }
    }
    Err("the decisions about the program do not settle".into())
}

fn crate_name(entry: &str) -> String {
    let short = entry.rsplit('.').next().unwrap_or(entry);
    crate::generate::snake(short).trim_end_matches('_').to_string()
}

struct Complaint {
    message: String,
    /// It is about who owns or lends a value, which another form of a place can settle.
    borrows: bool,
    rendered: String,
    /// Rust cannot tell what kind of number something is.
    vague: bool,
    /// The places in the text that it names.
    spans: Vec<(usize, usize)>,
}

/// A change to the text that rustc knows to be safe.
struct Fix {
    start: usize,
    end: usize,
    text: String,
}

struct Checker {
    directory: PathBuf,
}

impl Checker {
    fn new() -> Result<Checker, String> {
        let directory = std::env::temp_dir().join(format!("central-{}", std::process::id()));
        std::fs::create_dir_all(&directory).map_err(|e| format!("{}: {e}", directory.display()))?;
        Ok(Checker { directory })
    }

    fn check(&self, main: &str, support: Option<&str>) -> Result<(Vec<Complaint>, Vec<Fix>), String> {
        let fail = |e: std::io::Error| format!("{}: {e}", self.directory.display());
        let file = self.directory.join("main.rs");
        std::fs::write(&file, main).map_err(fail)?;
        std::fs::write(self.directory.join("support.rs"), support.unwrap_or_default()).map_err(fail)?;
        let run = Command::new("rustc")
            .args([
                "--edition",
                "2024",
                "--emit=metadata",
                "--error-format=json",
                "-C",
                "overflow-checks=off",
                "--out-dir",
            ])
            .arg(&self.directory)
            .arg(&file)
            .output()
            .map_err(|e| format!("rustc, which checks the program: {e}"))?;
        let mut errors = Vec::new();
        let mut fixes = Vec::new();
        for line in String::from_utf8_lossy(&run.stderr).lines() {
            let Ok(d) = serde_json::from_str::<Value>(line) else { continue };
            let message = d["message"].as_str().unwrap_or_default().to_string();
            if d["level"] == "error" && !message.starts_with("aborting") {
                let mut spans = Vec::new();
                let code = d["code"]["code"].as_str().unwrap_or_default();
                let vague = message.contains("{integer}") || message.contains("{float}");
                collect(&d, vague, &mut spans);
                let borrows = matches!(code, "E0106" | "E0310" | "E0373" | "E0381" | "E0382")
                    || code.starts_with("E05")
                    || code.starts_with("E07");
                errors.push(Complaint {
                    message,
                    borrows,
                    vague,
                    rendered: d["rendered"].as_str().unwrap_or_default().to_string(),
                    spans,
                });
            } else if d["level"] == "warning"
                && matches!(
                    d["code"]["code"].as_str(),
                    Some("unused_mut" | "unused_parens" | "unused_braces" | "unused_imports")
                )
            {
                for child in d["children"].as_array().into_iter().flatten() {
                    for s in child["spans"].as_array().into_iter().flatten() {
                        if s["suggestion_applicability"] == "MachineApplicable" && in_main(s) {
                            let at = |k: &str| s[k].as_u64().unwrap_or(0) as usize;
                            let text = s["suggested_replacement"].as_str().unwrap_or_default().to_string();
                            fixes.push(Fix { start: at("byte_start"), end: at("byte_end"), text });
                        }
                    }
                }
            }
        }
        if errors.is_empty() && !run.status.success() {
            return Err(format!("rustc failed: {}", String::from_utf8_lossy(&run.stderr)));
        }
        Ok((errors, fixes))
    }
}

impl Drop for Checker {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn in_main(span: &Value) -> bool {
    span["file_name"].as_str().is_some_and(|f| f.ends_with("main.rs"))
}

/// The places that a message names; with `help`, those of its advice, too.
fn collect(d: &Value, help: bool, out: &mut Vec<(usize, usize)>) {
    for s in d["spans"].as_array().into_iter().flatten() {
        // The place in the program, for what a macro wrote.
        let mut s = s;
        while !in_main(s) && s["expansion"]["span"].is_object() {
            s = &s["expansion"]["span"];
        }
        if in_main(s) {
            out.push((
                s["byte_start"].as_u64().unwrap_or(0) as usize,
                s["byte_end"].as_u64().unwrap_or(0) as usize,
            ));
        }
    }
    for c in d["children"].as_array().into_iter().flatten() {
        if help || c["level"] != "help" {
            collect(c, help, out);
        }
    }
}

/// How much a form costs the program: the least comes first.
fn cost(r: &Repair) -> u32 {
    match r {
        Repair::Start(..) | Repair::Typed(..) => 0,
        Repair::Clone(_) => 1,
        Repair::ByIndex(_) => 2,
        Repair::Own(..) | Repair::Take(..) => 3,
        Repair::Return(_) => 4,
        Repair::Hoist(_) => 5,
        Repair::Reload(_) => 6,
        Repair::PoolNode(_) => 7,
        Repair::Pool(_) => 8,
    }
}

/// The marks in `text`, as where each starts and ends and its number.
fn marks(text: &str) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find("/*~") {
        let start = from + i;
        let Some(len) = text[start..].find("~*/") else { break };
        if let Ok(n) = text[start + 3..start + len].parse() {
            out.push((start, start + len + 3, n));
        }
        from = start + len + 3;
    }
    out
}

/// The decision to move for a complaint: of those marked right at the places it names, the one
/// whose next form costs least; else one in the same function.
fn remedy(written: &Written, e: &Complaint, done: &HashSet<Repair>) -> Option<Repair> {
    let text = &written.main;
    let marks = marks(text);
    let new = |n: usize| written.marks.get(n).filter(|r| !done.contains(*r));
    if e.vague {
        return declared(text, e, &marks, &new).cloned();
    }
    let mut found: Vec<&Repair> = Vec::new();
    for (start, end) in &e.spans {
        for (from, to, n) in &marks {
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
                && let Some(r) = new(*n)
            {
                found.push(r);
            }
        }
    }
    if found.is_empty() && e.borrows {
        let start = e.spans.first()?.0;
        let (from, to) = function_around(text, start);
        found =
            marks.iter().filter(|(s, _, _)| *s >= from && *s < to).filter_map(|(_, _, n)| new(*n)).collect();
    }
    found.into_iter().min_by_key(|r| cost(r)).cloned()
}

/// The declaration behind a number whose kind Rust cannot tell: the one that rustc points at, else
/// the list that the line of the complaint reads, else the nearest list before it.
fn declared<'a>(
    text: &str,
    e: &Complaint,
    marks: &[(usize, usize, usize)],
    new: &dyn Fn(usize) -> Option<&'a Repair>,
) -> Option<&'a Repair> {
    let start = e.spans.first()?.0;
    let (from, _) = function_around(text, start);
    let line = &text[text[..start].rfind('\n').map_or(0, |i| i + 1)..start];
    let mut lists = Vec::new();
    for (_, to, n) in marks.iter().filter(|(s, _, _)| *s >= from && *s < start) {
        let Some(r @ Repair::Typed(..)) = new(*n) else { continue };
        let rest = &text[*to..];
        let head = rest.trim_start_matches("let ").trim_start_matches("mut ");
        let length = head.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(head.len());
        let end = to + (rest.len() - head.len()) + length;
        if e.spans.iter().any(|(s, _)| (*to..=end).contains(s)) {
            return Some(r);
        }
        if head[length..].starts_with(" = vec![") {
            lists.push((&head[..length], r));
        }
    }
    let named = |name: &str| line.split(|c: char| !c.is_alphanumeric() && c != '_').any(|w| w == name);
    lists.iter().rev().find(|(name, _)| named(name)).or(lists.last()).map(|(_, r)| *r)
}

fn function_around(text: &str, at: usize) -> (usize, usize) {
    let start = text[..at].rfind("\nfn ").map_or(0, |i| i + 1);
    let end = text[at..].find("\nfn ").map_or(text.len(), |i| at + i);
    (start, end)
}

fn apply(text: &str, mut fixes: Vec<Fix>) -> String {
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

fn without_marks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, end, _) in marks(text) {
        out.push_str(&text[at..start]);
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// The text as rustfmt lays it out, or as it is where rustfmt is not there.
fn format(text: &str) -> String {
    use std::io::Write;
    let run = Command::new("rustfmt")
        .args(["--edition", "2024", "--config", "use_small_heuristics=Max"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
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
