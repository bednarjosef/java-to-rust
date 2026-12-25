//! Types that the compiler finds out by itself are left out: the program says them only where it
//! has to.

use super::{Change, Texts, changed, report};
use crate::generate::closing;
use std::ops::Range;
use std::path::Path;

/// What makes something of a type that what it is for says already.
const MADE: [&str; 2] = [".collect::<", ".sum::<"];

/// Numbers that the compiler takes for ones of another type if only literals tell.
const OTHER: [&str; 11] = ["i8", "i16", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "usize", "f32"];

/// The program without the types that it builds without.
pub fn fewer(directory: &Path, texts: Texts, externs: &[String]) -> Texts {
    let mut candidates = found(&texts.main);
    for _ in 0..20 {
        if candidates.is_empty() {
            return texts;
        }
        let parts = candidates.iter().map(|c| (true, c.start, c.end, String::new()));
        let better = changed(&texts, &[Change(parts.collect())]);
        let Some(report) = report(directory, &better, externs) else { return texts };
        let errors = super::errors(&report);
        if errors.is_empty() {
            return better;
        }
        let mut wrong = Vec::new();
        for spans in &errors {
            let Some((at, _)) = spans.first() else { return texts };
            // The place of the error, in the text before.
            let at = candidates.iter().fold(*at, |at, c| if c.start <= at { at + c.len() } else { at });
            let end = statement(&texts.main, at);
            // Of the same statement if there is one, the closest after the place first.
            let near = (0..candidates.len()).min_by_key(|&i| {
                let c = candidates[i].start;
                let inside = end.contains(&c);
                (!inside, if c >= at { c - at } else { (at - c) * 2 })
            });
            wrong.extend(near);
        }
        wrong.sort_unstable();
        wrong.dedup();
        wrong.into_iter().rev().for_each(|i| _ = candidates.remove(i));
    }
    texts
}

/// The lines of the statement at a place, by how deep they are.
fn statement(text: &str, at: usize) -> Range<usize> {
    let start = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let deep = |line: &str| line.len() - line.trim_start().len();
    let first = deep(text[start..].lines().next().unwrap_or_default());
    let mut end = start;
    for (i, line) in text[start..].split_inclusive('\n').enumerate() {
        if i > 0 && deep(line.trim_end()) < first {
            break;
        }
        end += line.len();
        if deep(line.trim_end()) == first && line.trim_end().ends_with(';') {
            break;
        }
    }
    start..end
}

fn found(main: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    for name in MADE {
        for (at, _) in main.match_indices(name) {
            let open = at + name.len() - 1;
            if let Some(close) = angle(&main[open..]) {
                out.push(open - 2..open + close + 1);
            }
        }
    }
    for (at, _) in main.match_indices("let ") {
        let line = &main[at..at + main[at..].find('\n').unwrap_or(main.len() - at)];
        let Some((name, rest)) = line["let ".len()..].split_once(": ") else { continue };
        let named = name.trim_start_matches("mut ").chars().all(|c| c.is_alphanumeric() || c == '_');
        let Some((ty, value)) = rest.split_once(" = ").filter(|_| named) else { continue };
        let word = |t: &&str| !t.is_empty();
        let words =
            |t: &str| t.split(|c: char| !c.is_alphanumeric()).filter(word).any(|w| OTHER.contains(&w));
        // `let x: i64 = 0`, or what a method makes of the type that it is for.
        let told = value.ends_with("::new();") || value == "None;" || value.contains("::with_capacity(");
        if told && !words(ty) && closing(value).is_none() {
            let start = at + "let ".len() + name.len();
            out.push(start..start + ": ".len() + ty.len());
        }
    }
    out.sort_by_key(|r| r.start);
    out
}

/// Where the angle bracket that the text starts with is closed.
fn angle(text: &str) -> Option<usize> {
    let mut depth = 0;
    for (i, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            '>' if !text[..i].ends_with('-') => depth -= 1,
            ';' | '{' => return None,
            _ => {}
        }
        if depth == 0 {
            return Some(i);
        }
    }
    None
}
