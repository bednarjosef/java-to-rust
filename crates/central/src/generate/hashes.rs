//! Hash maps and sets that hash quickly: the library's own takes care that nobody can choose keys
//! that all land in one place, which a program that works on its own data does not need. One that
//! works with them in a loop has them from the crate `rustc-hash`.

/// The two files of the program with `FxHashMap` for `HashMap`, if that makes a difference.
pub fn quick(main: &str, support: Option<&str>) -> Option<(String, Option<String>)> {
    let looks = ["for ", "while ", "loop "].iter().any(|word| {
        main.lines()
            .any(|l| l.trim_start_matches(|c: char| c == '\'' || c == '}').trim_start().starts_with(word))
    });
    if !looks || main.contains("FxHash") {
        return None;
    }
    let with = with_fx(main)?;
    Some((with, support.map(|s| with_fx(s).unwrap_or_else(|| s.to_string()))))
}

fn with_fx(code: &str) -> Option<String> {
    let mut out = String::with_capacity(code.len());
    let mut names = Vec::new();
    for line in code.split_inclusive('\n') {
        let Some(list) =
            line.strip_prefix("use std::collections::").and_then(|l| l.trim_end().strip_suffix(';'))
        else {
            out.push_str(line);
            continue;
        };
        let list = list.trim_start_matches('{').trim_end_matches('}');
        let (hash, other): (Vec<&str>, Vec<&str>) =
            list.split(", ").partition(|n| matches!(*n, "HashMap" | "HashSet"));
        if hash.is_empty() {
            out.push_str(line);
            continue;
        }
        match &other[..] {
            [] => {}
            [one] => out.push_str(&format!("use std::collections::{one};\n")),
            _ => out.push_str(&format!("use std::collections::{{{}}};\n", other.join(", "))),
        }
        names = hash;
        match names[..] {
            [one] => out.push_str(&format!("use rustc_hash::Fx{one};\n")),
            _ => out.push_str("use rustc_hash::{FxHashMap, FxHashSet};\n"),
        }
    }
    for name in &names {
        for (from, to) in [
            (format!("{name}::new()"), format!("Fx{name}::default()")),
            (format!("{name}::from(["), format!("Fx{name}::from_iter([")),
            (format!("{name}::with_capacity("), format!("Fx{name}::with_capacity_and_hasher(")),
            (format!("{name}<"), format!("Fx{name}<")),
        ] {
            out = replaced(&out, &from, &to);
        }
    }
    (!names.is_empty()).then_some(out)
}

/// The code with `to` where `from` starts a word.
fn replaced(code: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let mut at = 0;
    for (i, _) in code.match_indices(from) {
        if code[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
            continue;
        }
        out.push_str(&code[at..i]);
        out.push_str(to);
        at = i + from.len();
        if to.ends_with("_and_hasher(")
            && let Some(end) = super::given::closing(&code[at - 1..])
        {
            out.push_str(&code[at..at - 1 + end]);
            out.push_str(", Default::default()");
            at = at - 1 + end;
        }
    }
    out.push_str(&code[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::quick;

    #[test]
    fn all_of_them() {
        let code = "use std::collections::{BTreeMap, HashMap};\n\nfn f(m: &mut HashMap<i32, i32>) {\n\
                    let mut n = HashMap::new();\nlet o = HashMap::from([(1, 2)]);\n\
                    let p = HashMap::with_capacity(m.len());\nfor (k, v) in m {\nn.insert(k, v);\n}\n}\n";
        let expected = "use std::collections::BTreeMap;\nuse rustc_hash::FxHashMap;\n\n\
                        fn f(m: &mut FxHashMap<i32, i32>) {\nlet mut n = FxHashMap::default();\n\
                        let o = FxHashMap::from_iter([(1, 2)]);\n\
                        let p = FxHashMap::with_capacity_and_hasher(m.len(), Default::default());\n\
                        for (k, v) in m {\nn.insert(k, v);\n}\n}\n";
        assert_eq!(quick(code, None), Some((expected.to_string(), None)));
        assert_eq!(quick("use std::collections::HashMap;\nlet m = HashMap::new();\n", None), None);
    }
}
