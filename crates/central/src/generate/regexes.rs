//! Patterns of texts: what the crate `regex` has for them.

use super::ops::{Inline, Items};
use super::{ATOM, Gen, Mode, UNARY, Val};
use crate::ir::*;
use crate::patterns::Pattern;

/// The pattern in the way that `regex` writes it. The front ends' patterns are close to that, but
/// `\d`, `\w` and `\s` are only about ASCII there: that is the same unless a text can have other
/// letters (`wide`). None for what `regex` does not have.
pub fn pattern(text: &str, wide: bool) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let keeps = Pattern::read(text).is_some_and(|p| p.keeps);
    let mut out = String::new();
    let mut class = 0;
    // How often the piece before matches has just been said.
    let mut times = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        let said = std::mem::replace(&mut times, class == 0 && matches!(c, '*' | '+' | '?' | '}'));
        match c {
            // What takes all and what can give some back are mostly the same.
            '+' if said && !keeps && class == 0 => times = false,
            '(' if class == 0 && !keeps && chars[i..].starts_with(&['(', '?', '>']) => {
                out.push_str("(?:");
                i += 2;
            }
            '\\' => {
                i += 1;
                match next? {
                    'd' if wide => out.push_str(if class > 0 { "0-9" } else { "[0-9]" }),
                    'w' if wide => out.push_str(if class > 0 { "0-9A-Za-z_" } else { "[0-9A-Za-z_]" }),
                    'D' if wide && class == 0 => out.push_str("[^0-9]"),
                    'W' if wide && class == 0 => out.push_str("[^0-9A-Za-z_]"),
                    'b' if wide => out.push_str("(?-u:\\b)"),
                    's' if wide => out.push_str(if class > 0 { " \\t-\\r" } else { "(?-u:\\s)" }),
                    'S' if wide && class == 0 => out.push_str("[^ \\t-\\r]"),
                    'D' | 'W' | 'S' | 'B' if wide => return None,
                    c @ ('d' | 'w' | 's' | 'D' | 'W' | 'S' | 'b' | 'B' | 'A' | 'z' | 't' | 'n' | 'r'
                    | 'f' | 'x' | 'u') => {
                        out.push('\\');
                        out.push(c);
                    }
                    'p' | 'P' => {
                        let end = (i + 1..chars.len()).find(|j| chars[*j] == '}')?;
                        let name: String = chars.get(i + 2..end)?.iter().collect();
                        out.push_str(&property(&name, chars[i] == 'P', class > 0)?);
                        i = end;
                    }
                    'Q' => {
                        let rest: String = chars[i + 1..].iter().collect();
                        let quoted = rest.split("\\E").next()?;
                        quoted.chars().for_each(|c| plain(c, class > 0, &mut out));
                        i += quoted.chars().count() + if rest.contains("\\E") { 2 } else { 0 };
                    }
                    'h' => out.push_str(if class > 0 { " \\t" } else { "[ \\t]" }),
                    'R' if class == 0 => out.push_str("(?:\\r\\n|[\\n\\r])"),
                    'k' if class == 0 => out.push_str("\\k"),
                    c @ '1'..='9' if class == 0 => out.extend(['\\', c]),
                    c if c.is_alphanumeric() => return None,
                    c => plain(c, class > 0, &mut out),
                }
            }
            '[' => {
                class += 1;
                out.push(c);
            }
            ']' if class > 0 => {
                class -= 1;
                out.push(c);
            }
            // Beside a class of its own it is no range: `[\w-.]`.
            '-' if class > 0 && of_class(&chars[..i]) && next != Some(']') => out.push_str("\\-"),
            _ => out.push(c),
        }
        i += 1;
    }
    Some(out)
}

/// Whether what goes before ends with a class, such as `\w`.
fn of_class(before: &[char]) -> bool {
    matches!(before, [.., '\\', 'd' | 'w' | 's' | 'D' | 'W' | 'S'])
}

/// The character itself, with a mark before it where it means something else.
fn plain(c: char, class: bool, out: &mut String) {
    let special = if class { "[]\\^-&~" } else { "\\.+*?()|[]{}^$#" };
    if special.contains(c) {
        out.push('\\');
    }
    out.push(c);
}

/// The characters of a block of Unicode, which `regex` has no names for.
fn block(name: &str) -> Option<&'static str> {
    Some(match name {
        "BasicLatin" => r"\x00-\x7F",
        "Latin1Supplement" => r"\x80-\xFF",
        "LatinExtendedA" => r"\u0100-\u017F",
        "LatinExtendedB" => r"\u0180-\u024F",
        "CombiningDiacriticalMarks" => r"\u0300-\u036F",
        "Greek" | "GreekandCoptic" | "GreekAndCoptic" => r"\u0370-\u03FF",
        "Cyrillic" => r"\u0400-\u04FF",
        "Hebrew" => r"\u0590-\u05FF",
        "Arabic" => r"\u0600-\u06FF",
        "Thai" => r"\u0E00-\u0E7F",
        "Hiragana" => r"\u3040-\u309F",
        "Katakana" => r"\u30A0-\u30FF",
        "CJKUnifiedIdeographs" => r"\u4E00-\u9FFF",
        "HangulSyllables" => r"\uAC00-\uD7AF",
        _ => return None,
    })
}

/// `\p{Alpha}`, and the like.
fn property(name: &str, not: bool, class: bool) -> Option<String> {
    let posix = match name {
        "Alpha" | "Lower" | "Upper" | "Digit" | "Alnum" | "Punct" | "Graph" | "Print" | "Blank" | "Cntrl"
        | "XDigit" | "Space" => name.to_ascii_lowercase(),
        "L" | "Lu" | "Ll" | "Lt" | "Lm" | "Lo" | "M" | "Mn" | "Mc" | "Me" | "N" | "Nd" | "Nl" | "No"
        | "P" | "Pc" | "Pd" | "Ps" | "Pe" | "Pi" | "Pf" | "Po" | "S" | "Sm" | "Sc" | "Sk" | "So" | "Z"
        | "Zs" | "Zl" | "Zp" | "Cc" | "Cf" => {
            return Some(format!(
                "\\{}{}",
                if not { 'P' } else { 'p' },
                if name.len() == 1 { name.to_string() } else { format!("{{{name}}}") }
            ));
        }
        _ if name.starts_with("In") => {
            let range = block(&name[2..].replace(['_', ' ', '-'], ""))?;
            return match (not, class) {
                (true, true) => None,
                (true, false) => Some(format!("[^{range}]")),
                (false, true) => Some(range.to_string()),
                (false, false) => Some(format!("[{range}]")),
            };
        }
        _ => {
            let of = match name.strip_prefix("Is")? {
                "Alphabetic" => "Alphabetic",
                "Uppercase" => "Uppercase",
                "Lowercase" => "Lowercase",
                "White_Space" => "White_Space",
                "Join_Control" => "Join_Control",
                "Digit" => "Nd",
                "Punctuation" => "P",
                "Latin" => "Latin",
                "Cyrillic" => "Cyrillic",
                "Greek" => "Greek",
                "Han" => "Han",
                _ => return None,
            };
            return Some(format!("\\{}{{{of}}}", if not { 'P' } else { 'p' }));
        }
    };
    let bare = format!("[:{}{posix}:]", if not { "^" } else { "" });
    Some(if class { bare } else { format!("[{bare}]") })
}

/// The names of kinds of characters in the written parts of a pattern that the program puts together.
fn named(text: &Expr) -> Expr {
    let mut text = text.clone();
    let parts = match &mut text.kind {
        ExprKind::Concat(parts) => &mut parts[..],
        ExprKind::Op(op, args) if op == "str.format" => match &mut args[0].kind {
            ExprKind::Concat(parts) => &mut parts[..],
            _ => &mut args[..1],
        },
        _ => return text,
    };
    for part in parts {
        let ExprKind::Str(written) = &mut part.kind else { continue };
        let mut out = String::new();
        let mut rest = written.as_str();
        while let Some((at, end)) = rest.find("\\p{").and_then(|at| Some((at, at + rest[at..].find('}')?))) {
            out.push_str(&rest[..at]);
            let kind = property(&rest[at + 3..end], false, true).filter(|p| p.starts_with('\\'));
            out.push_str(kind.as_deref().unwrap_or(&rest[at..=end]));
            rest = &rest[end + 1..];
        }
        out.push_str(rest);
        *written = out;
    }
    text
}

/// Whether a part of the pattern takes all that it can and gives nothing back, or has something else
/// to say of that with `(?`.
pub fn keeps(text: &Expr) -> bool {
    let mut found = false;
    let mut see = |e: &Expr| {
        let ExprKind::Str(written) = &e.kind else { return };
        // Without the characters that a mark goes before.
        let mut plain = String::new();
        let mut rest = written.chars();
        while let Some(c) = rest.next() {
            plain.push(if c == '\\' { rest.next().map_or(c, |_| ' ') } else { c });
        }
        found |= ["(?>", "++", "*+", "?+", "}+"].iter().any(|k| plain.contains(k));
    };
    walk_expr(text, &mut see, &mut |_| {});
    found
}

/// The text as it is, where marks would hide what it says: `r"\d+"`.
fn raw(text: &str) -> String {
    if !text.contains(['\\', '"']) || text.contains(['\n', '\r', '\0']) {
        return super::text::literal(text);
    }
    let mut marks = String::new();
    while text.contains(&format!("\"{marks}")) {
        marks.push('#');
    }
    format!("r{marks}\"{text}\"{marks}")
}

impl Gen<'_> {
    /// The value of a constant that is a pattern, whose texts may have any letter if `wide`.
    pub fn made_regex(&mut self, text: &Expr, wide: bool) -> String {
        self.panics = true;
        if let ExprKind::Str(s) = &text.kind {
            return match pattern(s, wide) {
                Some(p) if crate::patterns::Pattern::read(s).is_some() => {
                    format!("Regex::new({}).unwrap()", raw(&p))
                }
                _ => self.error(format!("the pattern {s:?}")),
            };
        }
        if keeps(text) && !self.f.fancy {
            return self.error("a pattern put together with parts that give nothing back");
        }
        let text = self.text_of(&named(text));
        format!("Regex::new({text}).unwrap()")
    }

    /// The places that a pattern finds, for a loop or a stream.
    pub fn regex_items(&mut self, name: &str, args: &[Expr], elem: crate::infer::Ty) -> Items {
        let (p, s) = (self.on(&args[0]), self.text_of(&args[1]));
        let how = if name.ends_with("_found") { "find_iter" } else { "captures_iter" };
        Items {
            code: format!("{p}.{how}({s}){}", if self.f.fancy { ".flatten()" } else { "" }),
            elem,
            mode: Mode::Own,
            temp: false,
            pair: false,
            strs: false,
            parts: Vec::new(),
        }
    }

    /// The parts of a text between what a pattern matches, for a loop or a stream.
    pub fn split_items(&mut self, name: &str, args: &[Expr], ty: crate::infer::Ty) -> Items {
        let (p, s) = (self.on(&args[0]), self.text_of(&args[1]));
        let each = if self.f.fancy { ".flatten()" } else { "" };
        let code = match args.get(2).filter(|_| name == "regex.split_limit").map(|n| &n.kind) {
            None | Some(ExprKind::Int(0)) => {
                self.helpers.insert(if self.f.fancy { "split_where" } else { "split_by" });
                format!("split_by(&{p}, {s}).into_iter()")
            }
            Some(ExprKind::Int(n)) if *n > 0 => format!("{p}.splitn({s}, {n}){each}"),
            Some(ExprKind::Int(_)) => format!("{p}.split({s}){each}"),
            Some(_) => self.error("split with a limit that is not a literal"),
        };
        let elem = self.f.arg(ty, 0);
        Items { code, elem, mode: Mode::Ref, temp: true, pair: false, strs: true, parts: Vec::new() }
    }

    pub fn regex(&mut self, e: &Expr, name: &str, args: &[Expr]) -> Val {
        let ty = self.f.of(e);
        let own = |g: &Self, code: String| g.own_val(code, ATOM, ty);
        // The crate for patterns that look around can give up on a text, and says so.
        let (of, sure) = if self.f.fancy { ("fancy_regex", ".unwrap()") } else { ("regex", "") };
        // What can be told of a pattern before is written into it.
        if name == "regex.whole" {
            let p = self.on(&args[0]);
            self.panics = true;
            return own(self, format!("Regex::new(&format!(\"^(?:{{}})$\", {p}.as_str())).unwrap()"));
        }
        if name == "regex.text" {
            let p = self.on(&args[0]);
            return Val { mode: Mode::Ref, ..own(self, format!("{p}.as_str()")) };
        }
        // The first place that it finds is the start, if it matches there.
        if let Some(Expr { kind: ExprKind::Op(at, p), .. }) = args.first()
            && at == "regex.start"
        {
            let (on, s) = (self.on(&p[0]), self.text_of(&args[1]));
            let code = match name {
                "regex.is_match" => format!("{on}.find({s}){sure}.is_some_and(|m| m.start() == 0)"),
                "regex.find" => format!("{on}.find({s}){sure}.filter(|m| m.start() == 0)"),
                "regex.captures" => {
                    format!("{on}.captures({s}){sure}.filter(|m| m.get(0).unwrap().start() == 0)")
                }
                _ => self.error("a pattern at the start of a text"),
            };
            return Val { null: name != "regex.is_match", ..own(self, code) };
        }
        if name == "regex.new" || name == "regex.compile" {
            let wide = self.f.wide(self.f.arg(ty, 0));
            if args.len() > 1 {
                let code = self.error("a pattern with options that are not written out");
                return own(self, code);
            }
            let code = if name == "regex.new" {
                self.made_regex(&args[0], wide)
            } else {
                let text = self.text_of(&named(&args[0]));
                let class = self.failure_class("Pattern");
                match self.fate(&class, false) {
                    super::exceptions::Fate::End => {
                        self.panics = true;
                        format!("Regex::new({text}).unwrap()")
                    }
                    fate => self.or_failure(format!("Regex::new({text}).ok()"), fate, &class, None),
                }
            };
            return own(self, code);
        }
        if name == "regex.quote" {
            let s = self.text_of(&args[0]);
            let owned = if self.f.fancy { ".into_owned()" } else { "" };
            return own(self, format!("{of}::escape({s}){owned}"));
        }
        let on = self.on(&args[0]);
        match name {
            "regex.is_match" => {
                let s = self.text_of(&args[1]);
                own(self, format!("{on}.is_match({s}){sure}"))
            }
            "regex.find" | "regex.captures" => {
                let s = self.text_of(&args[1]);
                Val { null: true, ..own(self, format!("{on}.{}({s}){sure}", &name[6..])) }
            }
            "regex.replace_all" | "regex.replace_first" => {
                let s = self.text_of(&args[1]);
                let how = if name == "regex.replace_all" { "replace_all" } else { "replace" };
                let new = match &args[2].kind {
                    ExprKind::Op(name, x) if name == "regex.as_it_is" => {
                        format!("{of}::NoExpand({})", self.text_of(&x[0]))
                    }
                    ExprKind::Lambda { .. } => {
                        let found = self.f.arg(self.f.of(&args[2]), 0);
                        let (p, body) = self.inline(&args[2], &[(found, Mode::Ref)], false, Inline::Own);
                        format!("|{p}: &Captures| {}", body.code)
                    }
                    // `$1` names a part of the match in one that the program computes, too.
                    _ => self.text_of(&args[2]),
                };
                own(self, format!("{on}.{how}({s}, {new}).into_owned()"))
            }
            "regex.split" | "regex.split_limit" => {
                let parts = self.split_items(name, args, ty);
                let made = parts.code.strip_suffix(".into_iter()").map(String::from);
                let collected = |code: &str| format!("{code}.collect::<Vec<_>>()");
                let code = if self.f.dynamic(parts.elem) {
                    collected(&format!("{}.map(String::from)", parts.code))
                } else {
                    made.unwrap_or_else(|| collected(&parts.code))
                };
                own(self, code)
            }
            "found.text" => Val { mode: Mode::Ref, ..own(self, format!("{on}.as_str()")) },
            "found.start" | "found.end" => {
                self.narrow_text(&args[0]);
                self.own_val(format!("{on}.{}()", &name[6..]), ATOM, self.f.size(ty))
            }
            "match.text" => {
                let which = self.which(&args[1]);
                Val { mode: Mode::Ref, prec: UNARY, ..own(self, format!("&{on}[{which}]")) }
            }
            "match.maybe" | "match.start" | "match.end" => {
                let get = match &args[1].kind {
                    ExprKind::Str(s) => format!("{on}.name({})", super::text::literal(s)),
                    _ => format!("{on}.get({})", self.which(&args[1])),
                };
                if name == "match.maybe" {
                    let code = format!("{get}.map(|part| part.as_str())");
                    return Val { mode: Mode::Ref, null: true, ..own(self, code) };
                }
                self.panics = true;
                self.narrow_text(&args[0]);
                self.own_val(format!("{get}.unwrap().{}()", &name[6..]), ATOM, self.f.size(ty))
            }
            _ => {
                let code = self.error(format!("the operation {name}"));
                own(self, code)
            }
        }
    }

    /// Positions count bytes, which are the letters only where all of them are plain.
    fn narrow_text(&mut self, found: &Expr) {
        if self.f.wide(self.f.of(found)) {
            self.error("a place that a pattern finds in a text with letters beyond ASCII");
        }
    }

    /// The number or the name of a part.
    fn which(&mut self, e: &Expr) -> String {
        match &e.kind {
            ExprKind::Str(s) => super::text::literal(s),
            _ => self.index(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::pattern;

    #[test]
    fn writes_patterns_as_regex_does() {
        let of = |t: &str| pattern(t, false).unwrap();
        assert_eq!(of(r"(\w+)\s*=\s*(\d+)"), r"(\w+)\s*=\s*(\d+)");
        assert_eq!(of(r"\p{Alpha}[\p{Digit}_]\/\-"), "[[:alpha:]][[:digit:]_]/-");
        assert_eq!(of(r"\Qa.b\E+"), r"a\.b+");
        assert_eq!(pattern(r"\d[\w.]", true).unwrap(), "[0-9][0-9A-Za-z_.]");
        assert_eq!(of(r"[\w-.]+@[a-z\d-]"), r"[\w\-.]+@[a-z\d-]");
        assert_eq!(of(r"(?>a*+|b++)c?+d{2,}+"), r"(?:a*|b+)c?d{2,}");
        assert_eq!(of(r"(?>a|ab)c++c"), r"(?>a|ab)c++c");
        assert_eq!(of(r"(a|(?<x>b))\1\k<x>(?=c)"), r"(a|(?<x>b))\1\k<x>(?=c)");
        assert_eq!(pattern(r"\Gx", false), None);
    }
}
