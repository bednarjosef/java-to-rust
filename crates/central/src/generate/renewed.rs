//! An entry of a map that is looked up and then given another value is changed in its place:
//!
//! ```text
//! if let Some(best) = best.get_mut(name) {
//!     *best = (*best).max(points);
//! }
//! ```

use super::bindings::closed;
use super::expr::mentions;
use super::given::{split, unmarked};
use super::ops::reached;

/// The test and what follows it, if it looks a key up and all ends with a new value for that key.
pub fn renewed(test: &str, then: &str) -> Option<(String, String)> {
    let (name, looked) = test.strip_prefix("let Some(")?.split_once(") = ")?;
    let (looked, copied) = match looked.strip_suffix(".copied()") {
        Some(looked) => (looked, true),
        None => (looked.trim_end_matches(".map(String::as_str)"), false),
    };
    let copy = copied || name.starts_with('&');
    let name = name.trim_start_matches('&');
    let plain = |c: char| c.is_alphanumeric() || c == '_';
    let at = looked.rfind(".get(")?;
    let (map, key) = (&looked[..at], looked[at + ".get(".len()..].strip_suffix(')')?);
    let bare = unmarked(map);
    if !name.chars().all(plain) || !bare.chars().all(|c| plain(c) || c == '.') || test.contains(" && ") {
        return None;
    }
    // The last statement is `map.insert(key, new);`.
    let call = format!("{bare}.insert(");
    let last = then.rfind(&call)?;
    let start = then[..last].rfind('\n').map_or(0, |n| n + 1);
    let open = last + call.len() - 1;
    let end = closed(then, open);
    if !unmarked(&then[start..last]).is_empty() || then[end..].trim() != ";" {
        return None;
    }
    let parts = split(&then[open + 1..end - 1])?;
    let [to, new] = &parts[..] else { return None };
    let root = bare.split('.').next().unwrap_or(bare);
    let plain_key = |k: &str| {
        let k = unmarked(k);
        let k = k.trim_start_matches(['&', '*']);
        k.trim_end_matches(".to_string()")
            .trim_end_matches(".clone()")
            .trim_end_matches(".as_str()")
            .to_string()
    };
    if plain_key(to) != plain_key(key) || mentions(new, root) || mentions(&then[..start], root) {
        return None;
    }
    let given = |code: &str| if copy { reached(code, name) } else { code.to_string() };
    Some((
        format!("let Some({name}) = {map}.get_mut({key})"),
        format!("{}*{name} = {};\n", given(&then[..start]), given(new)),
    ))
}

#[cfg(test)]
mod tests {
    use super::renewed;

    fn of(test: &str, then: &str) -> Option<String> {
        renewed(test, then).map(|(test, then)| format!("{test} {{ {} }}", then.trim_end()))
    }

    #[test]
    fn a_number() {
        assert_eq!(
            of("let Some(&n) = most.get(&key)", "most.insert(key, n.max(i) + n);\n").as_deref(),
            Some("let Some(n) = most.get_mut(&key) { *n = (*n).max(i) + *n; }")
        );
    }

    #[test]
    fn a_text() {
        assert_eq!(
            of(
                "let Some(a) = self.all.get(k)",
                "log(k);\nself.all.insert(k.to_string(), format!(\"{a}, {b}\"));\n"
            )
            .as_deref(),
            Some("let Some(a) = self.all.get_mut(k) { log(k);\n*a = format!(\"{a}, {b}\"); }")
        );
    }

    #[test]
    fn another_key_or_the_map_itself() {
        assert_eq!(of("let Some(&n) = m.get(&k)", "m.insert(j, n);\n"), None);
        assert_eq!(of("let Some(&n) = m.get(&k)", "m.insert(k, n + m.len());\n"), None);
        assert_eq!(of("let Some(&n) = m.get(&k)", "if n > 1 {\nm.insert(k, n);\n}\n"), None);
    }
}
