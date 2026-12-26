//! The helpers that finished programs use: what Rust's library has no equal of. A program gets a
//! `support.rs` with only those it needs, so that it depends on nothing.
//!
//! The files under `support/` become part of the programs written here: they are under the MIT or
//! Apache-2.0 license, whichever the reader prefers.

use std::collections::BTreeSet;

struct Part {
    /// What the generator asks for.
    key: &'static str,
    /// What the program can then name.
    names: &'static [&'static str],
    needs: &'static [&'static str],
    code: &'static str,
}

const fn part(
    key: &'static str,
    names: &'static [&'static str],
    needs: &'static [&'static str],
    code: &'static str,
) -> Part {
    Part { key, names, needs, code }
}

macro_rules! file {
    ($name:literal) => {
        include_str!(concat!("support/", $name, ".rs"))
    };
}

const PARTS: &[Part] = &[
    part("guard", &["guard"], &[], file!("guard")),
    part("Error", &[], &[], ""),
    part("with_closed", &["with_closed"], &[], file!("with_closed")),
    part("at", &["at"], &["no_element"], file!("at")),
    part("at_mut", &["at_mut"], &["no_element"], file!("at_mut")),
    part("no_element", &["no_element"], &[], file!("no_element")),
    part("unit", &["unit"], &["no_element", "to_char"], file!("unit")),
    part("part", &["part"], &["substring", "length"], file!("part")),
    part("HashCode", &["HashCode"], &[], file!("hash_code")),
    part("hash_sets", &[], &["HashCode"], file!("hash_sets")),
    part("Random", &["Random"], &[], file!("random")),
    part("gaussian", &["gaussian"], &["Random"], file!("gaussian")),
    part("random_index", &["index"], &["Random"], file!("random_index")),
    part("Input", &["Input"], &["is_space"], file!("input")),
    part("is_space", &["is_space"], &[], file!("is_space")),
    part("clock", &["nanos", "millis"], &[], file!("clock")),
    part("grouped", &["grouped"], &[], file!("grouped")),
    part("length", &["length"], &[], file!("length")),
    part("distance", &["distance"], &[], file!("distance")),
    part("start_of", &["start_of"], &[], file!("start_of")),
    part("to_char", &["to_char"], &[], file!("to_char")),
    part("substring", &["substring"], &["start_of"], file!("substring")),
    part("json_text", &["json_text"], &[], file!("json_text")),
    part("json_kind", &["json_kind"], &[], file!("json_kind")),
    part("json_len", &["json_len"], &[], file!("json_len")),
    part("position", &[], &["length"], file!("position")),
    part("index_of_from", &["index_of_from"], &["start_of", "position"], file!("index_of_from")),
    part(
        "last_index_of_from",
        &["last_index_of_from"],
        &["start_of", "position"],
        file!("last_index_of_from"),
    ),
    part("change_case", &["to_upper", "to_lower"], &[], file!("change_case")),
    part("encoded", &["encoded"], &[], file!("encoded")),
    part("decoded", &["decoded"], &[], file!("decoded")),
    part("property", &["property"], &[], file!("property")),
    part("digest_by", &["digest_by"], &[], file!("digest_by")),
    part("digest_size", &["digest_size"], &[], file!("digest_size")),
    part("split_by", &["split_by"], &[], file!("split_by")),
    part("split_where", &["split_by"], &[], file!("split_where")),
    part("split_runs", &["split_runs"], &[], file!("split_runs")),
    part("splitn_runs", &["splitn_runs"], &[], file!("splitn_runs")),
    part("take_run", &["take_run"], &[], file!("take_run")),
    part("replace_runs", &["replace_runs"], &[], file!("replace_runs")),
    part("shuffle", &["shuffle"], &["Random"], file!("shuffle")),
    part("average", &["average"], &[], file!("average")),
    part("sign", &["sign"], &[], file!("sign")),
    part("floor_div", &["floor_div"], &[], file!("floor_div")),
    part("to_radix", &["to_radix"], &[], file!("to_radix")),
    part("floor_mod", &["floor_mod"], &[], file!("floor_mod")),
    part("output", &["Flush"], &[], file!("output")),
    part("print", &["print!"], &["output"], file!("print")),
    part("println", &["println!"], &["output"], file!("println")),
    part("eprint", &["eprint!"], &["output"], file!("eprint")),
    part("eprintln", &["eprintln!"], &["output"], file!("eprintln")),
    part("normalized", &["normalized"], &[], file!("normalized")),
    part("way_between", &["way_between"], &[], file!("way_between")),
    part("names_in", &["names_in"], &[], file!("names_in")),
    part("EqualMap", &["EqualMap"], &[], file!("equal_map")),
    part("EqualSet", &["EqualSet"], &["EqualMap"], file!("equal_set")),
    part("exit_with", &["exit_with"], &["output"], file!("exit_with")),
];

/// Those for the operations of languages whose positions count from either end and whose whole numbers
/// round down. Only a program that has these
/// operations gives up their names.
const SIGNED: &[Part] = &[
    part("place", &["place"], &[], file!("place")),
    part("pick", &["pick"], &["place"], file!("pick")),
    part("pick_mut", &["pick_mut"], &["place"], file!("pick_mut")),
    part("span", &["span"], &[], file!("span")),
    part("letter", &["letter"], &[], file!("letter")),
    part("letters", &["letters"], &["span"], file!("letters")),
    part("zero_filled", &["zero_filled"], &[], file!("zero_filled")),
    part("title_case", &["title_case"], &[], file!("title_case")),
    part("capitalized", &["capitalized"], &[], file!("capitalized")),
    part("floor_mod_f64", &["floor_mod_f64"], &[], file!("floor_mod_f64")),
    part("power_mod", &["power_mod"], &[], file!("power_mod")),
    part("gcd", &["common_divisor"], &[], file!("gcd")),
    part("heap_list", &["heap_push", "heap_pop", "heap_make"], &[], file!("heap_list")),
    part("stepping", &["stepping"], &[], file!("stepping")),
    part("in_base", &["in_base"], &[], file!("in_base")),
    part("scientific", &["scientific"], &[], file!("scientific")),
    part("significant", &["significant"], &["scientific"], file!("significant")),
];

fn parts() -> impl Iterator<Item = &'static Part> {
    PARTS.iter().chain(SIGNED)
}

/// The parts that `helpers` name, and those that they need.
fn closed(helpers: &BTreeSet<&'static str>) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    let mut work: Vec<&str> = helpers.iter().copied().collect();
    while let Some(key) = work.pop() {
        if out.insert(key) {
            let part = parts().find(|p| p.key == key).unwrap_or_else(|| panic!("no helper {key}"));
            work.extend(part.needs);
        }
    }
    out
}

/// Whether a function of the program would hide a helper under this name. `signed`: the program can
/// have the operations of `SIGNED`.
pub fn helper(name: &str, signed: bool) -> bool {
    let more = if signed { SIGNED } else { &[] };
    PARTS.iter().chain(more).any(|p| p.names.contains(&name))
}

/// What a program with these helpers can name.
pub fn names(helpers: &BTreeSet<&'static str>) -> Vec<&'static str> {
    let keys = closed(helpers);
    parts().filter(|p| keys.contains(p.key)).flat_map(|p| p.names).copied().collect()
}

/// The text of `support.rs` for a program whose `main.rs` is `main`.
pub fn text(helpers: &BTreeSet<&'static str>, main: &str) -> Option<String> {
    // The generator can have asked for a helper in code that it then wrote another way.
    let words = crate::generate::Words::of(main);
    let named = |p: &Part| {
        p.names.iter().any(|n| words.has(n))
            || p.key == "HashCode" && main.contains(".hash_code()")
            || p.key == "gaussian" && main.contains(".gaussian()")
            || p.key == "random_index" && main.contains(".index(")
    };
    let used: BTreeSet<&'static str> = PARTS
        .iter()
        .filter(|p| helpers.contains(p.key) || p.names.len() > 1)
        .chain(SIGNED.iter().filter(|p| helpers.contains(p.key)))
        .filter(|p| named(p))
        .map(|p| p.key)
        .collect();
    let mut keys = closed(&used);
    if keys.contains("HashCode") && helpers.contains("hash_sets") {
        keys.insert("hash_sets");
    }
    if keys.contains("LinkedMap") && helpers.contains("debug_linked_map") {
        keys.insert("debug_linked_map");
    }
    let parts: Vec<&str> =
        parts().filter(|p| keys.contains(p.key) && !p.code.is_empty()).map(|p| p.code).collect();
    if parts.is_empty() {
        return None;
    }
    // Some lines are only for a program that keeps what it prints for a while.
    let buffered = keys.contains("output");
    let mut code = String::new();
    for line in parts.join("\n").lines() {
        match line.strip_suffix(" // buffered") {
            Some(line) if buffered => code.push_str(line),
            Some(_) => continue,
            None => code.push_str(line),
        }
        code.push('\n');
    }
    let mut uses = String::new();
    for (word, path) in [
        ("Borrow", "std::borrow::Borrow"),
        ("RefCell", "std::cell::RefCell"),
        ("Ordering", "std::cmp::Ordering"),
        ("HashMap", "std::collections::HashMap"),
        ("HashSet", "std::collections::HashSet"),
        ("BTreeMap", "std::collections::BTreeMap"),
        ("BTreeSet", "std::collections::BTreeSet"),
        ("VecDeque", "std::collections::VecDeque"),
        ("fmt", "std::fmt"),
        ("Display", "std::fmt::Display"),
        ("Hash", "std::hash::Hash"),
        ("IndexMap", "indexmap::IndexMap"),
        ("RawEntryMut", "indexmap::map::raw_entry_v1::{RawEntryApiV1, RawEntryMut}"),
        ("Hasher", "std::hash::Hasher"),
        ("BuildHasherDefault", "std::hash::BuildHasherDefault"),
        ("PhantomData", "std::marker::PhantomData"),
        ("NonZeroU32", "std::num::NonZeroU32"),
        ("Index", "std::ops::Index"),
        ("IndexMut", "std::ops::IndexMut"),
        ("Component", "std::path::Component"),
        ("Path", "std::path::Path"),
        ("PathBuf", "std::path::PathBuf"),
        ("Rc", "std::rc::Rc"),
    ] {
        if crate::generate::mentions(&code.replace("::Display", ""), word) {
            uses.push_str(&format!("use {path};\n"));
        }
    }
    if code.contains("json_") {
        uses.insert_str(0, "use serde_json::Value;\n");
    }
    Some(format!("//! What this program uses beyond Rust's own library.\n\n{uses}\n{code}"))
}
