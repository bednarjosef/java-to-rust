//! What a helper can do for types that the program never asks it about: `impl HashCode for f64` in a
//! program that only hashes texts. All of these go at first, and those come back that the compiler
//! misses.

use super::{Change, Texts, Tools, changed, said_of};
use crate::generate::edits::at;
use quote::ToTokens;
use serde_json::Value;
use std::collections::BTreeSet;
use syn::{Item, Type};

/// How often the compiler is asked: what comes back can need others.
const ROUNDS: usize = 5;

/// Traits of the library whose absence changes nothing but whether the program builds.
const PLAIN: [&str; 4] = ["Default", "Extend", "FromIterator", "IntoIterator"];

pub fn needed(tools: &Tools, texts: Texts) -> Texts {
    let Some(mut left_out) = texts.support.as_deref().map(candidates).filter(|c| !c.is_empty()) else {
        return texts;
    };
    for _ in 0..ROUNDS {
        let changes: Vec<Change> =
            left_out.iter().map(|(_, from, to)| Change(vec![(false, *from, *to, String::new())])).collect();
        let better = changed(&texts, &changes);
        // Who needs one of them does not name it, so all of the program is looked at.
        let Some(report) = said_of(tools, &better, true) else { return texts };
        let missed = missed(&report);
        if missed.is_empty() {
            let builds = !report
                .lines()
                .any(|l| l.contains("\"level\":\"error\"") || l.contains("\"level\": \"error\""));
            return if builds { better } else { texts };
        }
        let known = left_out.len();
        left_out.retain(|(of, ..)| !missed.contains(of));
        if left_out.len() == known || left_out.is_empty() {
            return texts;
        }
    }
    texts
}

/// Each of them with the kind of type that it is for, and where it is.
fn candidates(support: &str) -> Vec<(String, usize, usize)> {
    let Ok(file) = syn::parse_file(support) else { return Vec::new() };
    let own: BTreeSet<String> = file
        .items
        .iter()
        .filter_map(|i| if let Item::Trait(t) = i { Some(t.ident.to_string()) } else { None })
        .collect();
    let mut out = Vec::new();
    for item in &file.items {
        let Item::Impl(i) = item else { continue };
        let Some(name) = i.trait_.as_ref().and_then(|(_, path, _)| path.segments.last()) else { continue };
        let name = name.ident.to_string();
        if !own.contains(&name) && !PLAIN.contains(&name.as_str()) {
            continue;
        }
        let place = at(item);
        // Its comments and the empty line behind it go, too.
        let start = support[..place.start].rfind("\n\n").map_or(place.start, |n| n + 2).min(place.start);
        let end = place.end + support[place.end..].bytes().take_while(|b| *b == b'\n').count();
        out.push((kind(&i.self_ty), start, end));
    }
    out
}

/// What a type is at its outside, as `head` tells it of a type that the compiler names.
fn kind(ty: &Type) -> String {
    match ty {
        Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default(),
        Type::Reference(_) => "&".into(),
        Type::Slice(_) | Type::Array(_) => "[".into(),
        Type::Tuple(_) => "(".into(),
        _ => ty.to_token_stream().to_string(),
    }
}

/// The kinds of types that the compiler finds something missing for.
fn missed(report: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for said in report.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
        if said["level"] != "error" {
            continue;
        }
        let labels = said["spans"].as_array().into_iter().flatten().filter_map(|s| s["label"].as_str());
        for text in said["message"].as_str().into_iter().chain(labels) {
            // Every other part is between two marks.
            text.split('`').skip(1).step_by(2).for_each(|name| head(name, &mut out));
        }
    }
    out
}

fn head(name: &str, out: &mut BTreeSet<String>) {
    let name = name.trim();
    if let Some(of) = name.strip_prefix('&') {
        out.insert("&".into());
        let of = of.strip_prefix('\'').and_then(|l| l.split_once(' ')).map_or(of, |(_, of)| of);
        return head(of.strip_prefix("mut ").unwrap_or(of), out);
    }
    if let Some(first) = name.chars().next().filter(|c| matches!(c, '[' | '(')) {
        out.insert(first.to_string());
        return;
    }
    let path = name.split(['<', ' ']).next().unwrap_or(name);
    let path = path.strip_suffix(':').unwrap_or(path);
    out.insert(path.rsplit("::").next().unwrap_or(path).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_are_known_by_their_outside() {
        let of = |name: &str| {
            let mut out = BTreeSet::new();
            head(name, &mut out);
            out.into_iter().collect::<Vec<_>>().join(" ")
        };
        assert_eq!(of("i32: HashCode"), "i32");
        assert_eq!(of("Option<&str>: support::HashCode"), "Option");
        assert_eq!(of("&'a [String]"), "& [");
        assert_eq!(of("std::string::String"), "String");
    }

    #[test]
    fn what_a_helper_does_for_a_type_is_found_with_its_comment() {
        let text = "trait Code {}\n\n/// Of numbers.\nimpl Code for i32 {}\n\nimpl Drop for Guard {}\n";
        let found = candidates(text);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].0.as_str(), &text[found[0].1..found[0].2]),
            ("i32", "/// Of numbers.\nimpl Code for i32 {}\n\n")
        );
    }
}
