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
    part("exit_on_panic", &["exit_on_panic"], &[], file!("exit_on_panic")),
    part("exit_on_unguarded", &["exit_on_panic"], &["guarded"], file!("exit_on_unguarded")),
    part("guarded", &[], &[], file!("guarded")),
    part("guard", &["guard"], &["guarded"], file!("guard")),
    part("attempt", &["attempt"], &[], file!("attempt")),
    part("Error", &[], &[], ""),
    part("at", &["at"], &["no_element"], file!("at")),
    part("at_mut", &["at_mut"], &["no_element"], file!("at_mut")),
    part("item", &["item"], &["no_element"], file!("item")),
    part("item_mut", &["item_mut"], &["no_element"], file!("item_mut")),
    part("no_element", &[], &[], file!("no_element")),
    part("unit", &["unit"], &["no_element", "to_char"], file!("unit")),
    part("part", &["part"], &["substring", "length"], file!("part")),
    part("nonzero", &["nonzero"], &[], file!("nonzero")),
    part("size", &["size"], &[], file!("size")),
    part("Pool", &["Pool", "Id"], &[], file!("pool")),
    part("pool_release", &[], &["Pool"], file!("pool_release")),
    part("Fast", &["FastMap", "FastSet"], &[], file!("fast")),
    part("LinkedMap", &["LinkedMap"], &["Fast"], file!("linked_map")),
    part("LinkedSet", &["LinkedSet"], &["LinkedMap"], file!("linked_set")),
    part("ChainedMap", &["ChainedMap"], &["HashCode", "long_chain"], file!("chained_map")),
    part("ChainedSet", &["ChainedSet"], &["ChainedMap"], file!("chained_set")),
    part("long_chain", &[], &[], file!("long_chain")),
    part("HashCode", &["HashCode"], &[], file!("hash_code")),
    part("hash_places", &[], &["HashCode", "Pool"], file!("hash_places")),
    part("hash_sets", &[], &["HashCode"], file!("hash_sets")),
    part("Heap", &["Heap"], &[], file!("heap")),
    part("Random", &["Random"], &[], file!("random")),
    part("gaussian", &["gaussian"], &["Random"], file!("gaussian")),
    part("Input", &["Input"], &["is_space"], file!("input")),
    part("is_space", &["is_space"], &[], file!("is_space")),
    part("clock", &["nanos", "millis"], &[], file!("clock")),
    part("Show", &["show", "shown", "Show"], &["decimal"], file!("show")),
    part("show_linked_map", &[], &["Show", "LinkedMap"], file!("show_linked_map")),
    part("show_linked_set", &[], &["Show", "LinkedSet"], file!("show_linked_set")),
    part("show_chained_map", &[], &["Show", "ChainedMap"], file!("show_chained_map")),
    part("show_chained_set", &[], &["Show", "ChainedSet"], file!("show_chained_set")),
    part("show_heap", &[], &["Show", "Heap"], file!("show_heap")),
    part("join", &["join"], &[], file!("join")),
    part("or_null", &["or_null"], &[], file!("or_null")),
    part("decimal", &["decimal"], &["layout"], file!("decimal")),
    part("decimal_f32", &["decimal_f32"], &["decimal"], file!("decimal_f32")),
    part("layout", &[], &["digits"], file!("layout")),
    part("digits", &[], &[], file!("digits")),
    part("rounded", &[], &["digits"], file!("rounded")),
    part("fixed", &["fixed"], &["rounded"], file!("fixed")),
    part("commas", &[], &[], file!("commas")),
    part("fixed_grouped", &["fixed_grouped"], &["fixed", "commas"], file!("fixed_grouped")),
    part("grouped", &["grouped"], &["commas"], file!("grouped")),
    part("scientific", &["scientific"], &["rounded"], file!("scientific")),
    part("length", &["length"], &[], file!("length")),
    part("offset", &[], &[], file!("offset")),
    part("char_at", &["char_at"], &["to_char"], file!("char_at")),
    part("to_char", &["to_char"], &[], file!("to_char")),
    part("substring", &["substring"], &["offset"], file!("substring")),
    part("position", &["position"], &["length"], file!("position")),
    part("index_of_from", &["index_of_from"], &["offset", "position"], file!("index_of_from")),
    part("last_index_of_from", &["last_index_of_from"], &["offset", "position"], file!("last_index_of_from")),
    part("change_case", &["to_upper", "to_lower"], &[], file!("change_case")),
    part("compare_text", &["compare_text"], &["length"], file!("compare_text")),
    part("ends", &[], &[], file!("ends")),
    part("strings", &["strings"], &[], file!("strings")),
    part("split", &["split"], &["ends"], file!("split")),
    part("split_runs", &["split_runs"], &["ends"], file!("split_runs")),
    part("split_around", &["split_around"], &["ends"], file!("split_around")),
    part("splitn_runs", &["splitn_runs"], &[], file!("splitn_runs")),
    part("take_run", &["take_run"], &[], file!("take_run")),
    part("binary_search", &["binary_search"], &[], file!("binary_search")),
    part("replace_runs", &["replace_runs"], &[], file!("replace_runs")),
    part("take_first", &["take_first"], &[], file!("take_first")),
    part("copy_range", &["copy_range"], &[], file!("copy_range")),
    part("clone_within", &["clone_within"], &[], file!("clone_within")),
    part("nones", &["nones"], &[], file!("nones")),
    part("shuffle", &["shuffle"], &["Random"], file!("shuffle")),
    part("sorted", &["sorted"], &[], file!("sorted")),
    part("sorted_by", &["sorted_by"], &[], file!("sorted_by")),
    part("distinct", &["distinct"], &[], file!("distinct")),
    part("unique", &["unique"], &[], file!("unique")),
    part("first_max_by", &["first_max_by"], &[], file!("first_max_by")),
    part("compensated", &[], &[], file!("compensated")),
    part("sum_f64", &["sum_f64"], &["compensated"], file!("sum_f64")),
    part("average_f64", &["average_f64"], &["compensated"], file!("average_f64")),
    part("average", &["average"], &[], file!("average")),
    part("fmin", &["fmin"], &[], file!("fmin")),
    part("fmax", &["fmax"], &[], file!("fmax")),
    part("round", &["round"], &[], file!("round")),
    part("round_f32", &["round_f32"], &[], file!("round_f32")),
    part("sign", &["sign"], &[], file!("sign")),
    part("floor_div", &["floor_div"], &[], file!("floor_div")),
    part("hypot", &["hypot"], &[], file!("hypot")),
    part("cbrt", &["cbrt"], &[], file!("cbrt")),
    part("atan", &["atan"], &[], file!("atan")),
    part("atan2", &["atan2"], &["atan"], file!("atan2")),
    part("asin", &["asin", "acos"], &[], file!("asin")),
    part("log10", &["log10"], &[], file!("log10")),
    part("floor_mod", &["floor_mod"], &[], file!("floor_mod")),
    part("highest_one", &["highest_one"], &[], file!("highest_one")),
    part("output", &["Flush"], &[], file!("output")),
    part("print", &["print!"], &["output"], file!("print")),
    part("println", &["println!"], &["output"], file!("println")),
    part("eprint", &["eprint!"], &["output"], file!("eprint")),
    part("eprintln", &["eprintln!"], &["output"], file!("eprintln")),
    part("exit_with", &["exit_with"], &["output"], file!("exit_with")),
    part("highest_one_i64", &["highest_one_i64"], &[], file!("highest_one_i64")),
];

/// The parts that `helpers` name, and those that they need.
fn closed(helpers: &BTreeSet<&'static str>) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    let mut work: Vec<&str> = helpers.iter().copied().collect();
    while let Some(key) = work.pop() {
        if out.insert(key) {
            let part = PARTS.iter().find(|p| p.key == key).unwrap_or_else(|| panic!("no helper {key}"));
            work.extend(part.needs);
        }
    }
    out
}

/// Whether a function of the program would hide a helper under this name.
pub fn helper(name: &str) -> bool {
    PARTS.iter().any(|p| p.names.contains(&name))
}

/// What a program with these helpers can name.
pub fn names(helpers: &BTreeSet<&'static str>) -> Vec<&'static str> {
    let keys = closed(helpers);
    PARTS.iter().filter(|p| keys.contains(p.key)).flat_map(|p| p.names).copied().collect()
}

/// The text of `support.rs` for a program whose `main.rs` is `main`.
pub fn text(helpers: &BTreeSet<&'static str>, main: &str) -> Option<String> {
    // The generator can have asked for a helper in code that it then wrote another way.
    let named = |p: &Part| {
        p.names.iter().any(|n| crate::generate::mentions(main, n))
            || p.key == "HashCode" && main.contains(".hash_code()")
            || p.key == "pool_release"
            || p.key == "gaussian" && main.contains(".gaussian()")
    };
    let used: BTreeSet<&'static str> = PARTS
        .iter()
        .filter(|p| helpers.contains(p.key) || p.names.len() > 1)
        .filter(|p| named(p))
        .map(|p| p.key)
        .collect();
    let mut keys = closed(&used);
    if keys.contains("HashCode") && helpers.contains("hash_sets") {
        keys.insert("hash_sets");
    }
    for (shown, of) in [
        ("show_linked_map", "LinkedMap"),
        ("show_linked_set", "LinkedSet"),
        ("show_chained_map", "ChainedMap"),
        ("show_chained_set", "ChainedSet"),
        ("show_heap", "Heap"),
    ] {
        if keys.contains("Show") && keys.contains(of) {
            keys.insert(shown);
        }
    }
    if keys.contains("ChainedMap") && keys.contains("Pool") {
        keys.insert("hash_places");
    }
    let parts: Vec<&str> =
        PARTS.iter().filter(|p| keys.contains(p.key) && !p.code.is_empty()).map(|p| p.code).collect();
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
    if !crate::generate::mentions(main, "shown") {
        code = code.replace("pub(crate) use shown;\n", "");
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
        ("Hasher", "std::hash::Hasher"),
        ("BuildHasherDefault", "std::hash::BuildHasherDefault"),
        ("PhantomData", "std::marker::PhantomData"),
        ("NonZeroU32", "std::num::NonZeroU32"),
        ("Index", "std::ops::Index"),
        ("IndexMut", "std::ops::IndexMut"),
        ("Rc", "std::rc::Rc"),
    ] {
        if crate::generate::mentions(&code.replace("::Display", ""), word) {
            uses.push_str(&format!("use {path};\n"));
        }
    }
    Some(format!("//! What this program uses beyond Rust's own library.\n\n{uses}\n{code}"))
}
