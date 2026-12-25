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
    part("floor_mod", &["floor_mod"], &[], file!("floor_mod")),
    part("highest_one", &["highest_one"], &[], file!("highest_one")),
    part("highest_one_i64", &["highest_one_i64"], &[], file!("highest_one_i64")),
];

/// Those for the operations of languages whose positions count from either end, whose whole numbers
/// round down and whose values have texts as the program writes them. Only a program that has these
/// operations gives up their names.
const SIGNED: &[Part] = &[
    part("Literal", &["literal", "Literal"], &[], file!("literal")),
    part("literal_linked_map", &[], &["Literal", "LinkedMap"], file!("literal_linked_map")),
    part("or_none", &["or_none"], &[], file!("or_none")),
    part("place", &["place"], &[], file!("place")),
    part("pick", &["pick"], &["place"], file!("pick")),
    part("pick_mut", &["pick_mut"], &["place"], file!("pick_mut")),
    part("span", &["span"], &[], file!("span")),
    part("letter", &["letter"], &[], file!("letter")),
    part("letters", &["letters"], &["span"], file!("letters")),
    part("zero_filled", &["zero_filled"], &[], file!("zero_filled")),
    part("centered", &["centered"], &[], file!("centered")),
    part("title_case", &["title_case"], &[], file!("title_case")),
    part("capitalized", &["capitalized"], &[], file!("capitalized")),
    part("all_lines", &["all_lines"], &[], file!("all_lines")),
    part("character", &["char_of"], &[], file!("character")),
    part("div_floor", &["div_floor"], &[], file!("div_floor")),
    part("mod_floor", &["mod_floor"], &[], file!("mod_floor")),
    part("quotient", &["quotient"], &[], file!("quotient")),
    part("nonzero_f64", &["nonzero_f64"], &[], file!("nonzero_f64")),
    part("power", &["int_power"], &[], file!("power")),
    part("power_mod", &["power_mod"], &[], file!("power_mod")),
    part("shift_left", &["shift_left"], &[], file!("shift_left")),
    part("gcd", &["common_divisor"], &[], file!("gcd")),
    part("read_int", &["read_int"], &[], file!("read_int")),
    part("read_float", &["read_float"], &[], file!("read_float")),
    part("div_floor_f64", &["div_floor_f64"], &["nonzero_f64"], file!("div_floor_f64")),
    part("mod_floor_f64", &["mod_floor_f64"], &["nonzero_f64"], file!("mod_floor_f64")),
    part("power_f64", &["power_f64"], &[], file!("power_f64")),
    part("whole", &["to_whole"], &[], file!("whole")),
    part("rounded_to", &["rounded_to"], &[], file!("rounded_to")),
    part("not_negative", &["not_negative"], &[], file!("not_negative")),
    part("positive", &["above_zero"], &[], file!("positive")),
    part("sum_exactly", &["sum_exactly"], &[], file!("sum_exactly")),
    part("exponent", &["exponent"], &[], file!("exponent")),
    part("fixed_with_commas", &["fixed_with_commas"], &["commas"], file!("fixed_with_commas")),
    part("heap_list", &["heap_push", "heap_pop", "heap_make"], &[], file!("heap_list")),
    part("least", &["least"], &[], file!("least")),
    part("greatest", &["greatest"], &[], file!("greatest")),
    part("stepping", &["stepping"], &[], file!("stepping")),
    part("in_base", &["in_base"], &[], file!("in_base")),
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
    let named = |p: &Part| {
        p.names.iter().any(|n| crate::generate::mentions(main, n))
            || p.key == "HashCode" && main.contains(".hash_code()")
            || p.key == "gaussian" && main.contains(".gaussian()")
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
    if keys.contains("Literal") && keys.contains("LinkedMap") {
        keys.insert("literal_linked_map");
    }
    let parts: Vec<&str> =
        parts().filter(|p| keys.contains(p.key) && !p.code.is_empty()).map(|p| p.code).collect();
    if parts.is_empty() {
        return None;
    }
    let mut code = parts.join("\n");
    if !crate::generate::mentions(main, "shown") {
        code = code.replace("pub(crate) use shown;\n", "");
    }
    let mut uses = String::new();
    for (word, path) in [
        ("Borrow", "std::borrow::Borrow"),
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
