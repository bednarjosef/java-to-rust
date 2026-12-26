//! Containers that are filled right where they are made: `let v = vec![a, b];` for an empty one and
//! the two statements that put `a` and `b` into it.

use super::expr::mentions;

/// The empty containers, how each takes an element, and how it is written with some.
const EMPTY: [(&str, &str, &str, &str); 7] = [
    ("Vec", "push", "vec![", "]"),
    ("VecDeque", "push_back", "VecDeque::from([", "])"),
    ("BinaryHeap", "push", "BinaryHeap::from([", "])"),
    ("HashSet", "insert", "HashSet::from([", "])"),
    ("BTreeSet", "insert", "BTreeSet::from([", "])"),
    ("HashMap", "insert", "HashMap::from([", "])"),
    ("BTreeMap", "insert", "BTreeMap::from([", "])"),
];

/// A statement that makes an empty container: its name, and what is before `Kind::new()`.
struct Made<'a> {
    name: &'a str,
    head: &'a str,
    kind: usize,
}

/// `code` without the mark that it starts with.
pub fn unmarked(code: &str) -> &str {
    let rest = code.strip_prefix("/*~").and_then(|c| c.split_once("~*/"));
    rest.map_or(code, |(_, rest)| rest)
}

/// The closure `code` as a function of the type, which others beside it are then, too: each closure
/// has a type of its own.
pub fn as_type(code: &str, ty: &str) -> String {
    let (mark, bare) = code.split_at(code.len() - unmarked(code).len());
    if bare.starts_with('|') {
        format!("{mark}({bare}) as {ty}")
    } else if bare.starts_with("Rc::new(") {
        format!("{code} as {ty}")
    } else {
        code.to_string()
    }
}

fn made(code: &str) -> Option<Made<'_>> {
    let code = code.trim_end();
    let (head, value) = code.split_once(" = ")?;
    let name = unmarked(head).strip_prefix("let ")?;
    let name = name.strip_prefix("mut ").unwrap_or(name).split(':').next()?;
    if !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let kind = value.strip_suffix("::new();")?;
    let kind = EMPTY.iter().position(|(k, ..)| *k == kind)?;
    Some(Made { name, head, kind })
}

/// Goes through the code, without what its texts and characters say: `see` gets each place, what is
/// there, and how many brackets are open, and can end the search.
fn scan(text: &str, see: &mut dyn FnMut(usize, char, i32) -> bool) -> Option<i32> {
    let mut depth = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '"' => loop {
                match chars.next()?.1 {
                    '\\' => {
                        chars.next();
                    }
                    '"' => break,
                    _ => {}
                }
            },
            // A character, not a lifetime.
            '\'' => {
                let rest = &text[i + 1..];
                let end = if let Some(escaped) = rest.strip_prefix('\\') {
                    escaped.get(1..)?.find('\'').map(|n| n + 2)
                } else {
                    let one = rest.chars().next()?.len_utf8();
                    rest[one..].starts_with('\'').then_some(one)
                };
                if let Some(end) = end {
                    while chars.peek().is_some_and(|(at, _)| *at <= i + 1 + end) {
                        chars.next();
                    }
                }
            }
            _ => {}
        }
        if see(i, c, depth) {
            break;
        }
    }
    Some(depth)
}

/// Where the bracket that `text` starts with is closed.
pub fn closing(text: &str) -> Option<usize> {
    let mut end = None;
    scan(text, &mut |i, _, depth| {
        end = (depth == 0).then_some(i);
        end.is_some()
    });
    end
}

/// The parts of `text` between its commas, but not those within something. Without an answer for
/// text that ends within something, or closes what it did not open.
pub fn split(text: &str) -> Option<Vec<&str>> {
    let (mut from, mut out, mut fine) = (0, Vec::new(), true);
    let depth = scan(text, &mut |i, c, depth| {
        // The parameters of a closure have commas, too.
        fine &= depth >= 0 && (c != '|' || depth > 0);
        if c == ',' && depth == 0 {
            out.push(text[from..i].trim());
            from = i + 1;
        }
        !fine
    });
    let last = text[from..].trim();
    if !last.is_empty() {
        out.push(last);
    }
    (fine && depth == Some(0)).then_some(out)
}

/// What the statement `code` puts into the container.
fn put(code: &str, made: &Made, first: bool) -> Option<String> {
    let (_, method, ..) = EMPTY[made.kind];
    let rest = unmarked(code.trim_end()).strip_prefix(made.name)?.strip_prefix('.')?;
    let args = rest.strip_prefix(method)?.strip_prefix('(')?.strip_suffix(");")?;
    if mentions(args, made.name) || args.contains("return") || args.contains('?') {
        return None;
    }
    let parts = split(args)?;
    match (&parts[..], EMPTY[made.kind].0.ends_with("Map")) {
        ([item], false) => Some(item.to_string()),
        ([key, value], true) if first && as_type(value, "") != *value => {
            let (_, of) = made.head.split_once(": ")?;
            let kept = super::typed::element(&syn::parse_str(of).ok()?)?;
            Some(format!("({key}, {})", as_type(value, &of[super::edits::at(&kept)])))
        }
        ([key, value], true) => Some(format!("({key}, {value})")),
        _ => None,
    }
}

/// Puts what the statements after the one that makes a container put into it where it is made.
/// Each statement is what comes before it, and itself. `alike`: whether two elements of the container that
/// the statement makes can count as one and still be told apart. A sorted one keeps the first of them where
/// they are put into it one by one, and the last where it is made from all.
pub fn given<T>(parts: &mut Vec<(String, String, T)>, alike: &dyn Fn(&str, &T) -> bool) {
    let mut at = 0;
    while at < parts.len() {
        if let Some(this) = made(&parts[at].1) {
            let alone = EMPTY[this.kind].0.starts_with("BTree") && alike(&parts[at].1, &parts[at].2);
            let (mut items, mut taken) = (Vec::new(), Vec::new());
            let mut passed: Vec<String> = Vec::new();
            for (i, (pre, code, _)) in parts.iter().enumerate().skip(at + 1) {
                if !pre.is_empty() {
                    break;
                }
                if let Some(item) =
                    put(code, &this, items.is_empty()).filter(|i| !passed.iter().any(|n| mentions(i, n)))
                {
                    items.push(item);
                    taken.push(i);
                    if alone {
                        break;
                    }
                } else if let Some(other) = made(code) {
                    passed.push(other.name.to_string());
                } else {
                    break;
                }
            }
            if !items.is_empty() {
                let (.., open, close) = EMPTY[this.kind];
                parts[at].1 = format!("{} = {open}{}{close};", this.head, items.join(", "));
                for i in taken.into_iter().rev() {
                    parts.remove(i);
                }
            }
        }
        at += 1;
    }
}

/// The same for statements that are text already, one to a line.
pub fn given_in(code: &str) -> String {
    let mut parts: Vec<_> = code.lines().map(|l| (String::new(), l.to_string(), ())).collect();
    // What is in it is only known by its type, if that is there.
    let plain = ["<String", "<&", "<char", "<i", "<u", "<bool"];
    given(&mut parts, &|code, ()| !plain.iter().any(|of| code.contains(of)));
    parts.into_iter().map(|(_, line, ())| line + "\n").collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(code: &[&str]) -> Vec<String> {
        let mut parts: Vec<_> = code.iter().map(|c| (String::new(), c.to_string(), ())).collect();
        given(&mut parts, &|code, ()| code.contains("Card"));
        parts.into_iter().map(|p| p.1).collect()
    }

    #[test]
    fn a_sorted_set() {
        let code = |of: &str| {
            let made = format!("let mut s: BTreeSet<{of}> = BTreeSet::new();");
            after(&[&made, "s.insert(a);", "s.insert(b);"])
        };
        assert_eq!(code("i32"), ["let mut s: BTreeSet<i32> = BTreeSet::from([a, b]);"]);
        assert_eq!(code("Card"), ["let mut s: BTreeSet<Card> = BTreeSet::from([a]);", "s.insert(b);"]);
    }

    #[test]
    fn a_list() {
        let code = ["let mut v = Vec::new();", "v.push(f(1, 2));", "v.push(\"a, (\".to_string());", "g(&v);"];
        assert_eq!(after(&code), ["let mut v = vec![f(1, 2), \"a, (\".to_string()];", "g(&v);"]);
    }

    #[test]
    fn a_map() {
        let code = [
            "/*~3~*/let mut m: HashMap<char, i64> = HashMap::new();",
            "m.insert(')', 1);",
            "m.insert('\\'', 2);",
        ];
        assert_eq!(
            after(&code),
            ["/*~3~*/let mut m: HashMap<char, i64> = HashMap::from([(')', 1), ('\\'', 2)]);"]
        );
    }

    #[test]
    fn a_map_of_closures() {
        let code = [
            "let mut m: HashMap<&str, Rc<dyn Fn(i32) -> i32>> = HashMap::new();",
            "m.insert(\"+\", Rc::new(move |a| a + b));",
            "m.insert(\"-\", Rc::new(move |a| a - b));",
        ];
        let first = "(\"+\", Rc::new(move |a| a + b) as Rc<dyn Fn(i32) -> i32>)";
        let made = format!("HashMap::from([{first}, (\"-\", Rc::new(move |a| a - b))]);");
        assert_eq!(after(&code), [format!("let mut m: HashMap<&str, Rc<dyn Fn(i32) -> i32>> = {made}")]);
    }

    #[test]
    fn several_at_once() {
        let code = [
            "let mut a = HashSet::new();",
            "let mut b = VecDeque::new();",
            "a.insert(s);",
            "b.push_back(s);",
        ];
        assert_eq!(after(&code), ["let mut a = HashSet::from([s]);", "let mut b = VecDeque::from([s]);"]);
    }

    #[test]
    fn what_reads_it_stays() {
        let code = ["let mut v = Vec::new();", "v.push(1);", "v.push(v.len());"];
        assert_eq!(after(&code), ["let mut v = vec![1];", "v.push(v.len());"]);
        let code = ["let mut v = Vec::new();", "v.push(1).unwrap();"];
        assert_eq!(after(&code), code);
    }
}
