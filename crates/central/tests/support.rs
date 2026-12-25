//! The helpers that finished programs use, against Java: `java/SupportCases.java` calls the library
//! methods that they stand for, and prints what goes in and what comes out; here the helpers get
//! the same and must give the same.
//!
//! `SUPPORT_CASES="N SEED"` has it make N cases for each helper, from another seed.

mod common;

/// The helpers as a program has them: side by side in one module.
#[allow(dead_code, unused_imports)]
mod support {
    use std::borrow::Borrow;
    use std::cmp::Ordering;
    use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
    use std::fmt::{self, Display};
    use std::hash::{BuildHasherDefault, Hash, Hasher};
    use std::marker::PhantomData;

    macro_rules! helpers {
        ($($name:literal)*) => {$(include!(concat!("../src/support/", $name, ".rs"));)*};
    }

    helpers! {
        "average" "average_f64" "binary_search" "chained_map" "chained_set" "change_case" "char_at" "clone_within" "commas"
        "compare_text" "compensated" "copy_range" "decimal" "decimal_f32" "digits" "distinct" "ends"
        "fast" "first_max_by" "fixed" "fixed_grouped" "floor_div" "floor_mod" "fmax" "fmin" "gaussian" "grouped"
        "hash_code" "hash_sets" "heap" "highest_one" "highest_one_i64" "index_of_from" "input" "is_space" "join" "last_index_of_from" "layout" "length" "linked_map" "linked_set" "long_chain" "offset"
        "or_null" "position" "random" "replace_runs" "round" "round_f32"
        "rounded" "scientific" "show" "show_heap" "show_chained_map" "show_chained_set" "show_linked_map" "show_linked_set" "shuffle" "sign" "sorted"
        "sorted_by" "split" "split_around" "split_runs" "splitn_runs" "strings" "substring" "sum_f64"
        "take_first" "take_run" "to_char" "unique"
    }
}

use std::fmt::Display;
use support::*;

fn f64_of(bits: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(bits, 16).expect("the bits of a double"))
}

fn f32_of(bits: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(bits, 16).expect("the bits of a float"))
}

/// The bits, with one form for all that is not a number.
fn bits(x: f64) -> String {
    format!("{:x}", if x.is_nan() { f64::NAN.to_bits() } else { x.to_bits() })
}

fn bits_f32(x: f32) -> String {
    format!("{:x}", if x.is_nan() { f32::NAN.to_bits() } else { x.to_bits() })
}

fn text_of(hex: &str) -> String {
    let bytes =
        (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex digits"));
    String::from_utf8(bytes.collect()).expect("UTF-8")
}

fn hex(text: &str) -> String {
    text.bytes().map(|b| format!("{b:02x}")).collect()
}

fn hexes<T: AsRef<str>>(parts: impl IntoIterator<Item = T>) -> String {
    join(parts.into_iter().map(|p| hex(p.as_ref())), ",")
}

fn number<T: std::str::FromStr>(s: &str) -> T {
    s.parse().ok().unwrap_or_else(|| panic!("not a number: {s:?}"))
}

fn list<T>(s: &str, item: impl Fn(&str) -> T) -> Vec<T> {
    if s.is_empty() { Vec::new() } else { s.split(',').map(item).collect() }
}

fn shown<T: Display>(items: &[T]) -> String {
    join(items, ",")
}

/// The value as `format!` lays it out with the flags of a Java format.
fn laid_out(flags: &str, x: impl Display) -> String {
    match flags {
        "" => format!("{x}"),
        "3" => format!("{x:3}"),
        "10" => format!("{x:10}"),
        "12" => format!("{x:12}"),
        "-12" => format!("{x:<12}"),
        "+" => format!("{x:+}"),
        "+12" => format!("{x:+12}"),
        "010" => format!("{x:010}"),
        _ => panic!("the flags {flags:?}"),
    }
}

/// What the helper gives for the line's input, and how much of the line is input.
fn given(line: &[&str]) -> (usize, String) {
    let a = |i: usize| line[i];
    let tab = |parts: &[String]| parts.join("\t");
    match a(0) {
        "decimal" => (1, decimal(f64_of(a(1))).to_string()),
        "decimal_f32" => (1, decimal_f32(f32_of(a(1))).to_string()),
        "fixed" => (3, laid_out(a(1), fixed(f64_of(a(3)), number(a(2))))),
        "scientific" => (3, laid_out(a(1), scientific(f64_of(a(3)), number(a(2))))),
        "fixed_grouped" => (3, laid_out(a(1), fixed_grouped(f64_of(a(3)), number(a(2))))),
        "grouped" => (2, laid_out(a(1), grouped(number(a(2))))),
        "sum_f64" => (1, bits(sum_f64(list(a(1), f64_of).into_iter()))),
        "average_f64" => (1, average_f64(list(a(1), f64_of).into_iter()).map_or("none".into(), bits)),
        "average" => (1, average(list(a(1), number).into_iter()).map_or("none".into(), bits)),
        "round" => (1, round(f64_of(a(1))).to_string()),
        "round_f32" => (1, round_f32(f32_of(a(1))).to_string()),
        "sign" => (1, bits(sign(f64_of(a(1))))),
        "fmin" => (2, bits(fmin(f64_of(a(1)), f64_of(a(2))))),
        "fmax" => (2, bits(fmax(f64_of(a(1)), f64_of(a(2))))),
        "fmin_f32" => (2, bits_f32(fmin(f32_of(a(1)), f32_of(a(2))))),
        "fmax_f32" => (2, bits_f32(fmax(f32_of(a(1)), f32_of(a(2))))),
        "floor_div" => (2, floor_div(number::<i32>(a(1)), number(a(2))).to_string()),
        "floor_mod" => (2, floor_mod(number::<i32>(a(1)), number(a(2))).to_string()),
        "floor_div_i64" => (2, floor_div(number::<i64>(a(1)), number(a(2))).to_string()),
        "floor_mod_i64" => (2, floor_mod(number::<i64>(a(1)), number(a(2))).to_string()),
        "highest_one" => (1, highest_one(number(a(1))).to_string()),
        "highest_one_i64" => (1, highest_one_i64(number(a(1))).to_string()),
        "random" => (2, random_calls(number(a(1)), a(2))),
        "heap" => (1, heap_calls(a(1))),
        "length" => (1, length(&text_of(a(1))).to_string()),
        "compare_text" => (2, compare_text(&text_of(a(1)), &text_of(a(2))).to_string()),
        "substring" => (3, hex(substring(&text_of(a(1)), number(a(2)), number(a(3))))),
        "char_at" => (2, (char_at(&text_of(a(1)), number(a(2))) as u32).to_string()),
        "index_of_from" => (3, index_of_from(&text_of(a(1)), &text_of(a(2)), number(a(3))).to_string()),
        "last_index_of_from" => {
            (3, last_index_of_from(&text_of(a(1)), &text_of(a(2)), number(a(3))).to_string())
        }
        "position" => {
            let (s, t) = (text_of(a(1)), text_of(a(2)));
            (2, tab(&[position(&s, s.find(&t)).to_string(), position(&s, s.rfind(&t)).to_string()]))
        }
        "hash_text" => (1, text_of(a(1)).hash_code().to_string()),
        "upper" => (1, hex(&text_of(a(1)).to_uppercase())),
        "lower" => (1, hex(&text_of(a(1)).to_lowercase())),
        "split" => (2, split_by(&text_of(a(1)), a(2))),
        "replace_runs" => {
            let s = text_of(a(1));
            let replaced = match a(2) {
                "one" => replace_runs(&s, |c| ",;".contains(c), false, "<>"),
                _ => replace_runs(&s, space, true, "_"),
            };
            (2, hex(&replaced))
        }
        "join" => (1, hex(&join(list(a(1), text_of), ", "))),
        "change_case" => {
            let c = char::from_u32(number(a(1))).expect("a character");
            (1, tab(&[(to_upper(c) as u32).to_string(), (to_lower(c) as u32).to_string()]))
        }
        "binary_search" => {
            let (items, x) = (list(a(1), number::<i32>), number::<i32>(a(2)));
            (2, binary_search(&items, |it| it.cmp(&x)).to_string())
        }
        "copy_range" => (3, shown(&copy_range(&list(a(1), number::<i32>), number(a(2)), number(a(3)), 0))),
        "clone_within" => {
            let mut items = list(a(1), number::<i32>);
            clone_within(&mut items, number(a(2)), number(a(3)), number(a(4)));
            (4, shown(&items))
        }
        "first_max_by" => {
            let items = list(a(1), pair);
            let max = first_max_by(items.iter(), |a, b| a.0.cmp(&b.0)).map_or(-1, |it| it.1);
            let min = items.iter().min_by(|a, b| a.0.cmp(&b.0)).map_or(-1, |it| it.1);
            (1, tab(&[max.to_string(), min.to_string(), max.to_string()]))
        }
        "hash_f64" => (1, f64_of(a(1)).hash_code().to_string()),
        "hash_f32" => (1, f32_of(a(1)).hash_code().to_string()),
        "hash_i64" => (1, number::<i64>(a(1)).hash_code().to_string()),
        "hash_other" => {
            let codes = [
                true.hash_code(),
                false.hash_code(),
                'x'.hash_code(),
                (-5i8).hash_code(),
                (-300i16).hash_code(),
                None::<i32>.hash_code(),
            ];
            (0, tab(&codes.map(|c| c.to_string())))
        }
        "hash_list" => {
            let items = list(a(1), |x| if x == "null" { None } else { Some(number::<i32>(x)) });
            let set: FastSet<Option<i32>> = items.iter().copied().collect();
            (1, tab(&[items.hash_code().to_string(), set.hash_code().to_string()]))
        }
        "hash_entry" => (2, (text_of(a(1)), number::<i64>(a(2))).hash_code().to_string()),
        "is_space" => (1, is_space(char::from_u32(number(a(1))).expect("a character")).to_string()),
        "input" => (2, input_calls(&text_of(a(1)), a(2))),
        "chained" | "linked" => {
            let calls = Calls { linked: a(0) == "linked", size: number(a(2)), calls: a(3) };
            let of = match a(1) {
                "long" => calls.run(number::<i64>),
                "char" => calls.run(|k| char::from_u32(number(k)).expect("a character")),
                "text" | "twins" => calls.run(str::to_string),
                _ => calls.run(number::<i32>),
            };
            (3, of)
        }
        name => panic!("no helper {name}"),
    }
}

fn pair(s: &str) -> (i32, i32) {
    let (rank, id) = s.split_once(':').expect("two numbers");
    (number(rank), number(id))
}

/// The helper reads standard input, so each case has a process of its own: this test again, where
/// `reads_standard_input` makes the calls.
fn input_calls(input: &str, calls: &str) -> String {
    use std::io::Write;
    let mut child = std::process::Command::new(std::env::current_exe().expect("this test"))
        .args(["--exact", "reads_standard_input", "--nocapture"])
        .env("INPUT_CALLS", calls)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("this test runs");
    child.stdin.take().expect("a pipe").write_all(input.as_bytes()).expect("a reader");
    let output = String::from_utf8(child.wait_with_output().expect("an end").stdout).expect("UTF-8");
    output
        .lines()
        .find_map(|l| l.split_once("results: "))
        .map_or(output.clone(), |(_, results)| results.to_string())
}

#[test]
fn reads_standard_input() {
    let Ok(calls) = std::env::var("INPUT_CALLS") else { return };
    let mut input = Input::new();
    let results = calls.split_whitespace().map(|call| match call {
        "line" => input.next_line().map_or("none".into(), |s| format!("-{}", hex(&s))),
        "word" => input.next_word().map_or("none".into(), |s| hex(&s)),
        "int" => input.next_i32().map_or("none".into(), |n| n.to_string()),
        "long" => input.next_i64().map_or("none".into(), |n| n.to_string()),
        "double" => input.next_f64().map_or("none".into(), bits),
        "line?" => input.has_line().to_string(),
        "word?" => input.has_word().to_string(),
        "int?" => input.has_i32().to_string(),
        _ => input.has_f64().to_string(),
    });
    println!("results: {}", join(results, " "));
}

fn random_calls(seed: i64, calls: &str) -> String {
    let mut r = Random::new(seed);
    let results = calls.split_whitespace().map(|call| {
        let (call, more) = call.split_at(1);
        match call {
            "i" => r.next_i32().to_string(),
            "b" => r.below(number(more)).to_string(),
            "w" => {
                let (start, end) = pair(more);
                r.between(start, end).to_string()
            }
            "l" => r.next_i64().to_string(),
            "d" => bits(r.next_f64()),
            "f" => bits_f32(r.next_f32()),
            "z" => r.next_bool().to_string(),
            "g" => bits(r.gaussian()),
            _ => {
                let mut items: Vec<i32> = (0..number(more)).collect();
                shuffle(&mut items, &mut r);
                shown(&items)
            }
        }
    });
    join(results, " ")
}

fn heap_calls(calls: &str) -> String {
    let mut heap: Heap<(i32, i32)> = Heap::new(|a, b| a.0 < b.0);
    let mut results = Vec::new();
    let show = |t: &(i32, i32)| format!("{}:{}", t.0, t.1);
    for call in calls.split_whitespace() {
        let (call, more) = call.split_at(1);
        match call {
            "a" => heap.push(pair(more)),
            "p" => results.push(heap.pop().as_ref().map_or("null".into(), show)),
            "f" => heap.retain(|t| t.1 % number::<i32>(more) != 0),
            "r" => drop(heap.remove(number(more))),
            _ => heap = Heap::of(list(more, pair), |a, b| a.0 < b.0),
        }
    }
    results.push(join(heap.iter().map(show), ","));
    join(results, " ")
}

/// Calls to a map and a set.
struct Calls<'a> {
    linked: bool,
    size: i64,
    calls: &'a str,
}

/// The same calls to any kind of map and set. The first of the types' methods that make them are
/// for how the table starts.
macro_rules! calls {
    ($calls:expr, $key:expr, $map:ident, $set:ident, $new_map:expr, $new_set:expr, $copy_map:expr, $copy_set:expr, $all:ident, $place:ident, $set_value:expr) => {{
        let (key, code) = ($key, |k: &_| HashCode::hash_code(k));
        let mut map: $map<_, i32> = $new_map;
        let mut set: $set<_> = $new_set;
        let mut orders = Vec::new();
        for call in $calls.split_whitespace() {
            let (call, k) = call.split_at(1);
            match call {
                "c" => drop(map.entry(key(k)).or_insert(1)),
                "m" => drop(map.entry(key(k)).and_modify(|n| *n += 1).or_insert(1)),
                "r" => {
                    map.remove(&key(k));
                    set.remove(&key(k));
                }
                "a" => drop(map.$place(key(k)).or_insert(1)),
                "u" => match map.get(&key(k)).copied() {
                    Some(old) if old % 3 == 0 => drop(map.remove(&key(k))),
                    old => $set_value(&mut map, key(k), old.map_or(1, |n| n + 1)),
                },
                "f" => {
                    let m: i32 = number(k);
                    map.retain(|k, _| code(k) % m != 0);
                    set.retain(|k| code(k) % m != 0);
                }
                "P" => {
                    map.$all(list(k, key).into_iter().map(|k| (k, 1)));
                    set.extend(list(k, key));
                }
                "K" => {
                    map = $copy_map(map.iter().map(|(k, v)| (k.clone(), *v)));
                    set = $copy_set(set.iter().cloned());
                }
                "C" => {
                    map.clear();
                    set.clear();
                }
                "o" => orders.extend([keys(map.keys()), keys(set.iter())]),
                _ => {
                    map.insert(key(k), 1);
                    set.insert(key(k));
                }
            }
            assert_eq!(map.len(), map.iter().count());
        }
        orders.extend([keys(map.into_keys()), keys(set.into_iter())]);
        orders.join(" ")
    }};
}

impl Calls<'_> {
    fn run<K: HashCode + std::hash::Hash + Eq + Clone + KeyText>(
        &self,
        key: impl Fn(&str) -> K + Copy,
    ) -> String {
        if self.linked {
            return calls!(
                self.calls,
                key,
                LinkedMap,
                LinkedSet,
                LinkedMap::default(),
                LinkedSet::default(),
                LinkedMap::from_iter,
                LinkedSet::from_iter,
                extend,
                entry,
                |map: &mut LinkedMap<_, _>, k, v| assert!(map.insert(k, v).is_none_or(|n| n > 0))
            );
        }
        let size = usize::try_from(self.size);
        calls!(
            self.calls,
            key,
            ChainedMap,
            ChainedSet,
            size.map_or_else(|_| ChainedMap::default(), ChainedMap::with_capacity),
            size.map_or_else(|_| ChainedSet::default(), ChainedSet::with_capacity),
            ChainedMap::copy,
            ChainedSet::copy,
            put_all,
            place,
            |map: &mut ChainedMap<_, _>, k, v| map.entry(k).set(v)
        )
    }
}

trait KeyText {
    fn text(&self) -> String;
}

impl KeyText for char {
    fn text(&self) -> String {
        (*self as u32).to_string()
    }
}

macro_rules! key_texts {
    ($($type:ty)*) => {$(impl KeyText for $type {
        fn text(&self) -> String {
            self.to_string()
        }
    })*};
}

key_texts!(i32 i64 String);

impl<T: KeyText> KeyText for &T {
    fn text(&self) -> String {
        (*self).text()
    }
}

fn keys<K: KeyText>(keys: impl Iterator<Item = K>) -> String {
    join(keys.map(|k| k.text()), ",")
}

fn space(c: char) -> bool {
    c.is_ascii_whitespace() || c == '\x0b'
}

fn split_by(s: &str, how: &str) -> String {
    match how {
        "text" => hexes(split(s, ",")),
        "one" => hexes(split_runs(s, |c| matches!(c, ',' | ';'), false)),
        "spaces" => hexes(split_runs(s, space, true)),
        "around" => hexes(split_around(s, ",")),
        "limit3" => hexes(splitn_runs(s, 3, space)),
        _ => hexes(splitn_runs(s, 1, space)),
    }
}

#[test]
fn helpers_give_what_java_gives() {
    let cases = common::support_cases();
    let mut wrong: std::collections::BTreeMap<&str, (usize, Vec<String>)> = Default::default();
    let mut lines = 0;
    for line in cases.lines() {
        let parts: Vec<&str> = line.split('\t').collect();
        let (n, got) =
            std::panic::catch_unwind(|| given(&parts)).unwrap_or((parts.len() - 2, "fails".into()));
        let expected = parts[n + 1..].join("\t");
        lines += 1;
        if got != expected {
            let (count, shown) = wrong.entry(parts[0]).or_default();
            *count += 1;
            if shown.len() < 5 {
                shown.push(format!("  {}\n    Java {expected}\n    here {got}", parts[..=n].join(" ")));
            }
        }
    }
    assert!(lines > 1000, "SupportCases.java printed only {lines} lines");
    for (name, (count, shown)) in &wrong {
        println!("{name}: {count} differ\n{}", shown.join("\n"));
    }
    assert!(wrong.is_empty(), "helpers that differ from Java: {:?}", wrong.keys());
}
