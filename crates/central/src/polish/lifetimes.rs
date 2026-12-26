//! Texts that a function only looks at are `&str`: that they last as long as the program is for
//! what the program keeps.

use super::{Change, Texts, built, changed, errors};
use crate::generate::closing;
use std::ops::Range;
use std::path::Path;

const STATIC: &str = "'static ";

/// A function whose parameters or result have texts that last.
struct Function {
    all: Range<usize>,
    body: Range<usize>,
    /// Each parameter that is still to change, with the places of its lifetimes.
    params: Vec<(Range<usize>, Vec<usize>)>,
    /// How many of its parameters are borrowed.
    borrowed: usize,
    result: Vec<usize>,
    /// The result is a part of what the function is given.
    given: bool,
}

/// The program with the lifetimes away that it builds without.
pub fn shorter(directory: &Path, texts: Texts, externs: &[String]) -> Texts {
    // Within a function, the compiler finds out how long a text lasts.
    if !texts.main.contains(STATIC) {
        return texts;
    }
    let inside: Vec<Range<usize>> = functions(&texts.main).into_iter().map(|f| f.body).collect();
    let inside = |at: usize| inside.iter().any(|b| b.contains(&at));
    // What a closure is given can come from outside.
    let outside = |at: usize| {
        let line = texts.main[..at].rfind('\n').map_or(0, |n| n + 1);
        texts.main[line..at].contains('|')
    };
    let known = texts.main.match_indices(STATIC).map(|(at, _)| at);
    let known: Vec<usize> = known.filter(|at| inside(*at) && !outside(*at)).collect();
    let part = |at| (true, at, at + STATIC.len(), String::new());
    let least = changed(&texts, &[Change(known.into_iter().map(part).collect())]);
    let fine = built(directory, &least, externs).is_some_and(|report| errors(&report).is_empty());
    let least = if fine { least } else { texts };
    params(directory, least, externs)
}

/// The program with the lifetimes away from the parameters of its functions.
fn params(directory: &Path, texts: Texts, externs: &[String]) -> Texts {
    let part = |at| (true, at, at + STATIC.len(), String::new());
    let mut functions = functions(&texts.main);
    for _ in 0..12 {
        functions.retain(|f| !f.params.is_empty());
        if functions.is_empty() {
            return texts;
        }
        let places = |f: &Function| {
            let result = if f.given { &f.result[..] } else { &[] };
            f.params.iter().flat_map(|p| &p.1).chain(result).copied().collect::<Vec<_>>()
        };
        let mut gone: Vec<usize> = functions.iter().flat_map(places).collect();
        gone.sort_unstable();
        let better = changed(&texts, &[Change(gone.iter().copied().map(part).collect())]);
        let Some(report) = built(directory, &better, externs) else { return texts };
        // A place of the new text, in the one before.
        let before = |at: usize| gone.iter().fold(at, |at, g| if *g <= at { at + STATIC.len() } else { at });
        let errors = errors(&report);
        if errors.is_empty() {
            return better;
        }
        for spans in &errors {
            let spans: Vec<(usize, &String)> = spans.iter().map(|(at, l)| (before(*at), l)).collect();
            let Some((at, _)) = spans.first() else { return texts };
            let Some(f) = functions.iter_mut().find(|f| f.all.contains(at)) else { return texts };
            let returned = spans.iter().any(|(_, l)| l.starts_with("returning this value"));
            if returned && !f.given && f.borrowed == 1 && !f.result.is_empty() {
                f.given = true;
                continue;
            }
            let many = f.params.len();
            f.params.retain(|(p, _)| !spans.iter().any(|(at, _)| p.contains(at)));
            if f.params.len() == many {
                f.params.clear();
            }
        }
    }
    texts
}

fn functions(main: &str) -> Vec<Function> {
    let mut out = Vec::new();
    for (at, _) in main.match_indices("fn ") {
        let line = main[..at].rfind('\n').map_or(0, |n| n + 1);
        if !matches!(main[line..at].trim(), "" | "pub" | "const" | "pub const") {
            continue;
        }
        let Some(open) = main[at..].find('(').map(|n| at + n) else { continue };
        let Some(close) = closing(&main[open..]).map(|n| open + n) else { continue };
        let Some(body) = main[close..].find('{').map(|n| close + n) else { continue };
        let Some(end) = closing(&main[body..]).map(|n| body + n) else { continue };
        let lasting = |r: Range<usize>| -> Vec<usize> {
            main[r.clone()].match_indices(STATIC).map(|(i, _)| r.start + i).collect()
        };
        let Some(parts) = crate::generate::split(&main[open + 1..close]) else { continue };
        let ranges = parts.iter().map(|p| {
            let start = p.as_ptr() as usize - main.as_ptr() as usize;
            start..start + p.len()
        });
        let ranges: Vec<Range<usize>> = ranges.collect();
        let borrowed = ranges.iter().filter(|r| main[(*r).clone()].contains('&')).count();
        let params = ranges.into_iter().map(|r| (r.clone(), lasting(r))).filter(|p| !p.1.is_empty());
        let params: Vec<_> = params.collect();
        out.push(Function {
            all: at..end,
            body: body..end,
            params,
            borrowed,
            result: lasting(close..body),
            given: false,
        });
    }
    out
}
