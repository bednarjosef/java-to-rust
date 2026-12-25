//! The arguments of the program, as `main` asks for them: by the one it wants, where it only reads
//! each to have a number instead of the usual one, else as a list.

use super::expr::mentions;

/// `if !args.is_empty() { args[0].parse::<T>().unwrap() } else { USUAL }`: where it starts and ends,
/// which argument it is, its type, and the value that stands for it.
struct Asked<'a> {
    start: usize,
    end: usize,
    which: usize,
    kind: &'a str,
    usual: &'a str,
}

fn asked<'a>(body: &'a str, name: &str) -> Option<Asked<'a>> {
    let there = [format!("if !{name}.is_empty() {{ "), format!("if {name}.len() > ")];
    let start = there.iter().filter_map(|t| body.find(&**t)).min()?;
    let rest = &body[start..];
    let (least, rest) = match rest.strip_prefix(&*there[0]) {
        Some(rest) => (0, rest),
        None => {
            let (least, rest) = rest.strip_prefix(&*there[1])?.split_once(" { ")?;
            (least.parse().ok()?, rest)
        }
    };
    let (which, rest) = rest.strip_prefix(name)?.strip_prefix('[')?.split_once("].parse::<")?;
    let which: usize = which.parse().ok()?;
    let (kind, rest) = rest.split_once(">().unwrap() } else { ")?;
    let (usual, after) = rest.split_once(" }")?;
    let plain = usual.chars().all(|c| c.is_alphanumeric() || "_.-:".contains(c));
    (which == least && plain).then(|| Asked { start, end: body.len() - after.len(), which, kind, usual })
}

/// The body of `main`, in which `name` stands for the arguments, with what gives it its value.
pub fn arguments(body: &str, name: &str, word: &str) -> String {
    // What is written, and the part of it that was there before.
    let (mut out, mut kept) = (String::new(), String::new());
    let mut rest = body;
    while let Some(a) = asked(rest, name) {
        // A constant says its type itself.
        let named = a.usual.starts_with(|c: char| c.is_ascii_uppercase());
        let kind = if named { String::new() } else { format!("::<{}>", a.kind) };
        out.push_str(&rest[..a.start]);
        kept.push_str(&rest[..a.start]);
        out.push_str(&format!(
            "std::env::args().nth({}).map_or({}, |arg| arg.parse{kind}().unwrap())",
            a.which + 1,
            a.usual
        ));
        rest = &rest[a.end..];
    }
    out.push_str(rest);
    // `name: value` is a field of something else.
    let asks = |code: &str| mentions(&code.replace(&format!("{name}: "), ""), name);
    if !asks(&kept) && !asks(rest) {
        return out;
    }
    format!("let {word}{name}: Vec<String> = std::env::args().skip(1).collect();\n{}", lent(body, name))
}

/// The code, in which `name` was a loan of the list, for the list itself.
fn lent(body: &str, name: &str) -> String {
    let is_name = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::new();
    let mut from = 0;
    // Where the texts of the program begin and end.
    let (mut quotes, mut escaped) = (Vec::new(), false);
    for (i, c) in body.char_indices() {
        if c == '"' && !escaped && !body[..i].ends_with('\'') {
            quotes.push(i);
        }
        escaped = c == '\\' && !escaped;
    }
    for (i, _) in body.match_indices(name) {
        if quotes.partition_point(|q| *q < i) % 2 == 1 {
            continue;
        }
        let before = body[..i].chars().next_back();
        let after = body[i + name.len()..].chars().next();
        let other =
            before.is_some_and(|c| is_name(c) || matches!(c, '.' | '&' | '{')) || after.is_some_and(is_name);
        let field = body[i + name.len()..].starts_with(": ");
        if !other && !field && !matches!(after, Some('.' | '[')) {
            out.push_str(&body[from..i]);
            out.push('&');
            from = i;
        }
    }
    out + &body[from..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_number() {
        let body =
            "let n = if !args.is_empty() { args[0].parse::<i32>().unwrap() } else { ROUNDS };\nrun(n);\n";
        assert_eq!(
            arguments(body, "args", ""),
            "let n = std::env::args().nth(1).map_or(ROUNDS, |arg| arg.parse().unwrap());\nrun(n);\n"
        );
    }

    #[test]
    fn two_numbers() {
        let body = "f(if args.len() > 1 { args[1].parse::<i64>().unwrap() } else { 5 });\n";
        assert_eq!(
            arguments(body, "args", ""),
            "f(std::env::args().nth(2).map_or(5, |arg| arg.parse::<i64>().unwrap()));\n"
        );
    }

    #[test]
    fn the_list() {
        let body = "let c = Call { args: list };\n";
        assert_eq!(arguments(body, "args", ""), body);
        let body = "run(args, args.len(), \"args\");\n";
        assert_eq!(
            arguments(body, "args", ""),
            "let args: Vec<String> = std::env::args().skip(1).collect();\nrun(&args, args.len(), \"args\");\n"
        );
    }
}
