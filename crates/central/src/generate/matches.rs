//! A `match` on the kind of an object as one would write it by hand: what every kind does stands
//! before it, what most of them do is the `_` arm, and one that tells two answers apart is a test.

use super::expr::mentions;
use crate::oracle::without_marks;

/// An arm: its pattern, and what it runs, without braces.
struct Arm {
    pattern: String,
    code: String,
}

impl Arm {
    fn kinds(&self) -> Vec<&str> {
        self.pattern.split(" | ").collect()
    }

    /// The names that the pattern gives to what the variant holds.
    fn names(&self) -> Vec<&str> {
        let inside = self.pattern.split(['{', '(', '}', ')']).skip(1).step_by(2);
        inside.flat_map(|i| i.split(',')).map(|n| n.trim()).filter(|n| !["", "..", "_"].contains(n)).collect()
    }

    fn written(&self) -> String {
        let (pattern, code) = (&self.pattern, self.code.trim_end());
        if code.is_empty() {
            format!("{pattern} => {{}}\n")
        } else if code.lines().count() == 1
            && !code.ends_with(';')
            && crate::trim::end_of(code, 0) >= code.len()
        {
            format!("{pattern} => {code},\n")
        } else {
            format!("{pattern} => {{\n{code}\n}}\n")
        }
    }
}

const NEVER: &str = "unreachable!()";

/// `match subject { arms }`. `nothing`: it gives no value. `known`: every kind there is has its arm.
pub fn matched(subject: &str, arms: Vec<(String, String)>, nothing: bool) -> String {
    let mut arms: Vec<Arm> = arms.into_iter().map(|(p, c)| Arm { pattern: p, code: bare(&c) }).collect();
    let mut before = String::new();
    if nothing {
        while let Some(first) = common(&arms) {
            for arm in arms.iter_mut().filter(|a| a.code != NEVER) {
                let end = crate::trim::end_of(&arm.code, 0).min(arm.code.len());
                arm.code = arm.code[end..].trim_start().to_string();
            }
            before.push_str(&format!("{}\n", first));
        }
    }
    if arms.iter().all(|a| a.code.is_empty() || a.code == NEVER) {
        return before;
    }
    let truth = |a: &Arm| a.code == "true" || a.code == "false" || a.code == NEVER;
    if arms.iter().all(|a| truth(a) && (a.names().is_empty())) {
        let side = |of: &str| {
            let of: Vec<&str> =
                arms.iter().filter(|a| a.code == of && a.pattern != "_").flat_map(Arm::kinds).collect();
            one_of(&of)
        };
        let (yes, no) = (side("true"), side("false"));
        let count = |s: &str| s.split(" | ").count();
        return if yes.is_empty() || no.is_empty() {
            arms[0].code.clone()
        } else if count(&no) == 1 && count(&yes) > 1 {
            format!("!matches!({subject}, {no})")
        } else {
            format!("matches!({subject}, {yes})")
        };
    }
    let acts = arms.iter().filter(|a| !a.code.is_empty() && a.code != NEVER).count();
    if nothing && acts == 1 && arms.iter().any(|a| a.code.is_empty()) {
        let arm = arms.iter().find(|a| !a.code.is_empty() && a.code != NEVER).expect("counted");
        if arm.pattern != "_" {
            let code = arm.code.trim_end();
            return if arm.names().is_empty() {
                format!("{before}if matches!({subject}, {}) {{\n{code}\n}}\n", arm.pattern)
            } else {
                format!("{before}if let {} = {subject} {{\n{code}\n}}\n", arm.pattern)
            };
        }
    }
    // What nobody can reach is not said where another arm is open to all.
    let never = arms.iter().any(|a| a.code == NEVER);
    if never || !arms.iter().any(|a| a.pattern == "_") {
        let most = arms
            .iter()
            .enumerate()
            .filter(|(_, a)| a.code != NEVER && a.names().is_empty())
            .max_by_key(|(_, a)| a.kinds().len())
            .filter(|(_, a)| {
                a.kinds().len() > 2 || a.kinds().len() == 2 && (never || a.pattern.contains(".."))
            })
            .map(|(i, _)| i);
        if let Some(i) = most
            && arms.len() > 1
        {
            let mut arm = arms.remove(i);
            arms.retain(|a| a.code != NEVER);
            arm.pattern = "_".into();
            arms.push(arm);
        }
    }
    if let [arm] = &arms[..]
        && arm.names().is_empty()
    {
        return format!("{before}{}", arm.code);
    }
    let arms: String = arms.iter().map(Arm::written).collect();
    format!("{before}match {subject} {{\n{arms}}}")
}

/// The code of an arm without what only makes it one.
fn bare(code: &str) -> String {
    let code = code.trim();
    if code == "{}" {
        return String::new();
    }
    if let Some(inside) = code.strip_prefix("{\n").and_then(|c| c.strip_suffix('}')) {
        return inside.trim_end().to_string();
    }
    code.strip_suffix(',').unwrap_or(code).to_string()
}

/// The statement that every arm begins with, if there is one that has nothing to do with the kind.
fn common(arms: &[Arm]) -> Option<String> {
    let first = |a: &Arm| {
        let end = crate::trim::end_of(&a.code, 0).min(a.code.len());
        a.code[..end].trim().trim_end_matches(';').to_string()
    };
    let mut run = arms.iter().filter(|a| a.code != NEVER);
    let one = first(run.next()?);
    let simple = !one.is_empty() && !one.starts_with("let ") && !one.contains(['\n', '{']);
    let plain = without_marks(&one);
    let same = arms
        .iter()
        .filter(|a| a.code != NEVER)
        .all(|a| without_marks(&first(a)) == plain && !a.names().iter().any(|n| mentions(&plain, n)));
    (simple && same && arms.len() > 1).then(|| format!("{one};"))
}

/// Two tests for the kind of the same thing, one after the other, are one that names both kinds:
/// `matches!(x, Shape::Round | Shape::Square)`. Whether that is all there is to the test, too.
pub fn either(l: &str, r: &str, and: bool) -> Option<(String, bool)> {
    let sign = if and { " && " } else { " || " };
    let (before, l) = l.rsplit_once(sign).map_or(("", l), |(b, last)| (b, last));
    let (not, l, r) = match and {
        true => ("!", l.strip_prefix('!')?, r.strip_prefix('!')?),
        false => ("", l, r),
    };
    let ((head, one), (other, two)) = (kinds(l)?, kinds(r)?);
    if head != other {
        return None;
    }
    let tail = if head.contains('|') { "))" } else { ")" };
    let test = format!("{not}{head}{one} | {two}{tail}");
    if before.is_empty() { Some((test, true)) } else { Some((format!("{before}{sign}{test}"), false)) }
}

/// A test for the kind of something that has a name or is in a list: what comes before the kinds, and
/// those.
fn kinds(test: &str) -> Option<(&str, &str)> {
    let name = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "_.&*[]".contains(c));
    let at = match test.strip_prefix("matches!(") {
        Some(rest) => {
            let (of, _) = rest.split_once(", ")?;
            name(of).then_some("matches!(".len() + of.len() + 2)?
        }
        None => {
            let (of, rest) = test.split_once(".is_some_and(|it| matches!(")?;
            let (inner, rest) = rest.split_once(", ")?;
            (name(of) && name(inner)).then_some(test.len() - rest.len())?
        }
    };
    let (head, rest) = test.split_at(at);
    let kinds = rest.strip_suffix(if head.contains('|') { "))" } else { ")" })?;
    let plain = |k: &str| {
        let k = k.strip_suffix("(..)").or(k.strip_suffix(" { .. }")).unwrap_or(k);
        !k.is_empty() && k.chars().all(|c| c.is_alphanumeric() || "_:".contains(c))
    };
    kinds.split(" | ").all(plain).then_some((head, kinds))
}

/// The patterns with `|` between them: `'0'..='9'` for three letters or more that follow each other.
pub fn one_of<T: AsRef<str>>(patterns: &[T]) -> String {
    let letter = |p: &T| {
        let mut inside = p.as_ref().strip_prefix('\'')?.strip_suffix('\'')?.chars();
        inside.next().filter(|c| *c != '\\' && inside.next().is_none())
    };
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < patterns.len() {
        let first = letter(&patterns[i]).map(u32::from);
        let follows = |(k, p): &(usize, &T)| letter(p).map(u32::from) == first.map(|c| c + *k as u32);
        let run = first.map_or(1, |_| patterns[i..].iter().enumerate().take_while(follows).count());
        if run > 2 {
            out.push(format!("{}..={}", patterns[i].as_ref(), patterns[i + run - 1].as_ref()));
            i += run;
        } else {
            out.push(patterns[i].as_ref().to_string());
            i += 1;
        }
    }
    out.join(" | ")
}
