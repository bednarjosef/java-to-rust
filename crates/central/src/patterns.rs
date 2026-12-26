//! What a pattern of a text says: which of its parts are there whenever it matches, and whether it
//! can match nothing at all.

use crate::ir::{Expr, ExprKind, walk, walk_expr};
use crate::specialize::Closed;
use std::collections::BTreeSet;

/// A pattern: the ways in which it can match, each a row of pieces.
#[derive(Debug)]
pub struct Pattern {
    ways: Ways,
    /// The names of its parts in brackets, from the first on.
    pub parts: Vec<Option<String>>,
    /// Whether some part of it has to give nothing back, which changes what it matches.
    pub keeps: bool,
    /// Whether that is so, it looks around, or it goes back to what a part matched: that is more than
    /// the crate `regex` does.
    pub fancy: bool,
}

type Ways = Vec<Vec<Piece>>;

#[derive(Debug)]
struct Piece {
    /// It matches at least once.
    least: bool,
    /// How often it matches is not written out: `x+`, `x{2,3}`.
    varies: bool,
    /// It takes all that it can, and gives nothing back: `x++`.
    keeps: bool,
    what: What,
}

#[derive(Debug)]
enum What {
    /// Some character, one of these.
    One(Letters),
    /// A place between characters.
    Between,
    /// The end of the text, or of a line, which one of these follows.
    End(Letters),
    /// What is in brackets, with its number if a program can ask for it.
    Group(Option<usize>, Ways),
    /// What is in brackets and gives nothing back once it has matched: `(?>x)`.
    Kept(Ways),
}

impl What {
    fn within(&self) -> Option<&Ways> {
        match self {
            What::Group(_, ways) | What::Kept(ways) => Some(ways),
            What::One(_) | What::Between | What::End(_) => None,
        }
    }
}

impl Pattern {
    /// None if the pattern has something in it that Rust's patterns do not have.
    pub fn read(text: &str) -> Option<Pattern> {
        let mut r =
            Reader { chars: text.chars().collect(), at: 0, parts: Vec::new(), lines: false, fancy: false };
        let ways = r.ways()?;
        // Most of Rust's patterns always give back what others need. It is the same where nothing could.
        let keeps = !back(&ways, Letters::NONE);
        let fancy = r.fancy || keeps;
        (r.at == r.chars.len()).then_some(Pattern { ways, parts: r.parts, keeps, fancy })
    }

    /// The numbers of the parts that are there in each match where those in `missing` are not.
    pub fn sure(&self, missing: &BTreeSet<usize>) -> BTreeSet<usize> {
        sure(&self.ways, missing).unwrap_or_default()
    }

    /// Whether it matches nothing in some places and something in others. A search for such a
    /// pattern goes on in its own way in each language.
    pub fn sometimes_empty(&self) -> bool {
        empty(&self.ways) && full(&self.ways)
    }

    /// Whether it can match the text between two characters.
    pub fn empty(&self) -> bool {
        empty(&self.ways)
    }

    pub fn has_ways(&self) -> bool {
        self.ways.len() > 1
    }
}

fn sure(ways: &Ways, missing: &BTreeSet<usize>) -> Option<BTreeSet<usize>> {
    let way = |way: &Vec<Piece>| -> Option<BTreeSet<usize>> {
        let mut out = BTreeSet::new();
        for piece in way.iter().filter(|p| p.least) {
            let number = if let What::Group(number, _) = &piece.what { *number } else { None };
            let Some(within) = piece.what.within() else { continue };
            if number.is_some_and(|n| missing.contains(&n)) {
                return None;
            }
            out.extend(sure(within, missing)?);
            out.extend(number);
        }
        Some(out)
    };
    ways.iter().filter_map(way).reduce(|a, b| a.intersection(&b).copied().collect())
}

fn empty(ways: &Ways) -> bool {
    let nothing = |p: &Piece| {
        !p.least
            || match &p.what {
                What::One(_) => false,
                What::Between | What::End(_) => true,
                What::Group(_, within) | What::Kept(within) => empty(within),
            }
    };
    ways.iter().any(|way| way.iter().all(nothing))
}

fn full(ways: &Ways) -> bool {
    ways.iter().flatten().any(|p| match &p.what {
        What::One(_) => true,
        What::Between | What::End(_) => false,
        What::Group(_, within) | What::Kept(within) => full(within),
    })
}

/// Characters: those of ASCII one by one, and whether any others are among them.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Letters(u128, bool);

impl Letters {
    const NONE: Letters = Letters(0, false);
    const ALL: Letters = Letters(u128::MAX, true);

    /// The letter in both cases, as an option can make them one.
    fn of(c: char) -> Letters {
        if !c.is_ascii() {
            return Letters(0, true);
        }
        Letters(1 << c.to_ascii_lowercase() as u32 | 1 << c.to_ascii_uppercase() as u32, false)
    }

    /// What `\d` and the like stand for.
    fn named(c: char) -> Letters {
        let such = |is: fn(&char) -> bool| {
            (0..128u8).map(char::from).filter(is).map(Letters::of).fold(Letters::NONE, Letters::and)
        };
        match c {
            'd' => such(char::is_ascii_digit),
            'w' => such(|c| c.is_ascii_alphanumeric() || *c == '_'),
            's' => such(|c| matches!(c, ' ' | '\t'..='\r')),
            'D' | 'W' | 'S' => Letters::named(c.to_ascii_lowercase()).others(),
            'n' => Letters::of('\n'),
            'r' => Letters::of('\r'),
            't' => Letters::of('\t'),
            c if c.is_alphanumeric() => Letters::ALL,
            c => Letters::of(c),
        }
    }

    fn and(self, more: Letters) -> Letters {
        Letters(self.0 | more.0, self.1 || more.1)
    }

    fn others(self) -> Letters {
        Letters(!self.0, true)
    }

    fn meets(self, other: Letters) -> bool {
        self.0 & other.0 != 0 || self.1 && other.1
    }
}

/// What the pieces can begin with, where `then` follows them.
fn begins(pieces: &[Piece], then: Letters) -> Letters {
    let mut out = Letters::NONE;
    for piece in pieces {
        out = out.and(match &piece.what {
            What::One(some) | What::End(some) => *some,
            What::Between => Letters::ALL,
            What::Group(_, ways) | What::Kept(ways) => begin(ways, Letters::NONE),
        });
        let passed = !piece.least
            || match &piece.what {
                What::One(_) => false,
                What::Between | What::End(_) => true,
                What::Group(_, ways) | What::Kept(ways) => empty(ways),
            };
        if !passed {
            return out;
        }
    }
    out.and(then)
}

fn begin(ways: &Ways, then: Letters) -> Letters {
    ways.iter().map(|way| begins(way, then)).fold(Letters::NONE, Letters::and)
}

/// Each piece of the ways with what can follow it.
fn followed(ways: &Ways, then: Letters) -> impl Iterator<Item = (&Piece, Letters)> {
    ways.iter()
        .flat_map(move |way| way.iter().enumerate().map(move |(i, p)| (p, begins(&way[i + 1..], then))))
}

/// Whether the parts that give nothing back match the same if they do.
fn back(ways: &Ways, then: Letters) -> bool {
    followed(ways, then).all(|(piece, then)| {
        let fine = !piece.keeps && !matches!(piece.what, What::Kept(_)) || settled(piece, then);
        fine && piece.what.within().is_none_or(|within| back(within, after(piece, within, then)))
    })
}

/// What can follow what is in the brackets of the piece.
fn after(piece: &Piece, within: &Ways, then: Letters) -> Letters {
    if piece.varies { begin(within, Letters::NONE).and(then) } else { then }
}

/// Whether the next character always tells how the piece goes on, so that nothing it could give back
/// would be of use.
fn settled(piece: &Piece, then: Letters) -> bool {
    let first = begins(std::slice::from_ref(piece), Letters::NONE);
    if piece.varies && first.meets(then) {
        return false;
    }
    let Some(within) = piece.what.within() else { return true };
    if piece.varies && empty(within) {
        return false;
    }
    let then = after(piece, within, then);
    let ways: Vec<Letters> = within.iter().map(|way| begins(way, then)).collect();
    ways.iter().enumerate().all(|(i, a)| ways[..i].iter().all(|b| !a.meets(*b)))
        && followed(within, then).all(|(p, then)| settled(p, then))
}

struct Reader {
    chars: Vec<char>,
    at: usize,
    parts: Vec<Option<String>>,
    /// `$` is also at the end of a line.
    lines: bool,
    /// It looks around, or goes back to what a part matched.
    fancy: bool,
}

impl Reader {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn next(&mut self) -> Option<char> {
        self.at += 1;
        self.chars.get(self.at - 1).copied()
    }

    fn ways(&mut self) -> Option<Ways> {
        let mut out = vec![Vec::new()];
        while let Some(c) = self.peek().filter(|c| *c != ')') {
            self.at += 1;
            if c == '|' {
                out.push(Vec::new());
                continue;
            }
            let what = match c {
                '^' => What::Between,
                '$' if self.lines => What::End(Letters::of('\n').and(Letters::of('\r'))),
                '$' => What::End(Letters::NONE),
                '.' => What::One(Letters::ALL),
                '(' => match self.group()? {
                    Some(group) => group,
                    None => continue,
                },
                '[' => What::One(self.class()?),
                '\\' => match self.next()? {
                    'z' => What::End(Letters::NONE),
                    'b' | 'B' | 'A' => What::Between,
                    'G' | 'Z' => return None,
                    c @ ('k' | '1'..='9') => {
                        if c == 'k' {
                            while self.next()? != '>' {}
                        }
                        self.fancy = true;
                        // What the part matched can be nothing.
                        let some = What::One(Letters::ALL);
                        let some = Piece { least: false, varies: true, keeps: false, what: some };
                        What::Group(None, vec![vec![some]])
                    }
                    'Q' => {
                        // Each character for itself.
                        let mut some = false;
                        while let Some(c) = self.next() {
                            if c == '\\' && self.peek() == Some('E') {
                                self.at += 1;
                                break;
                            }
                            some = true;
                        }
                        if some { What::One(Letters::ALL) } else { What::Between }
                    }
                    'p' | 'P' if self.peek() == Some('{') => {
                        while self.next()? != '}' {}
                        What::One(Letters::ALL)
                    }
                    c => What::One(Letters::named(c)),
                },
                c => What::One(Letters::of(c)),
            };
            let (least, varies, keeps) = self.times()?;
            out.last_mut().expect("there is one").push(Piece { least, varies, keeps, what });
        }
        Some(out)
    }

    /// What follows an open bracket. The inner None is for options, such as `(?i)`.
    fn group(&mut self) -> Option<Option<What>> {
        let mut number = None;
        let mut kept = false;
        if self.peek() == Some('?') {
            self.at += 1;
            match self.peek()? {
                ':' => self.at += 1,
                // What stands around the place is no part of what is found.
                '=' | '!' => return self.around(),
                '<' if matches!(self.chars.get(self.at + 1), Some('=' | '!')) => {
                    self.at += 1;
                    return self.around();
                }
                '>' => {
                    self.at += 1;
                    kept = true;
                }
                '<' => {
                    self.at += 1;
                    let mut name = String::new();
                    while let Some(c) = self.next().filter(|c| *c != '>') {
                        if !c.is_ascii_alphanumeric() {
                            return None;
                        }
                        name.push(c);
                    }
                    self.parts.push(Some(name));
                    number = Some(self.parts.len());
                }
                _ => loop {
                    match self.next()? {
                        ')' => return Some(None),
                        ':' => break,
                        // Space in the pattern means nothing then.
                        'x' => return None,
                        'm' => self.lines = true,
                        'i' | 's' | 'u' | '-' => {}
                        _ => return None,
                    }
                },
            }
        } else {
            self.parts.push(None);
            number = Some(self.parts.len());
        }
        let within = self.ways()?;
        let what = if kept { What::Kept(within) } else { What::Group(number, within) };
        (self.next() == Some(')')).then_some(Some(what))
    }

    /// The rest of a look at what comes next, or before.
    fn around(&mut self) -> Option<Option<What>> {
        self.at += 1;
        self.fancy = true;
        self.ways()?;
        (self.next() == Some(')')).then_some(Some(What::Between))
    }

    /// The rest of a class of characters.
    fn class(&mut self) -> Option<Letters> {
        let mut depth = 1;
        let mut some = Letters::NONE;
        // Whether it is one of single characters, ranges and classes with a name.
        let mut plain = true;
        let not = self.peek() == Some('^');
        self.at += usize::from(not);
        let mut before = None;
        while depth > 0 {
            let c = self.next()?;
            let mut now = None;
            match c {
                '\\' => {
                    let c = self.next()?;
                    plain &= !matches!(c, 'p' | 'P' | 'Q' | 'x' | 'u');
                    some = some.and(Letters::named(c));
                    now = Some(c).filter(|c| !c.is_alphanumeric());
                }
                '[' => (depth, plain) = (depth + 1, false),
                ']' => depth -= 1,
                '&' if self.peek() == Some('&') => plain = false,
                '-' if before.is_some() && self.peek().is_some_and(|c| c != ']') => {
                    let to = self.next()?;
                    plain &= to != '\\' && to != '[';
                    let all = before.unwrap_or(to)..=to;
                    some = all.take(128).map(Letters::of).fold(some, Letters::and);
                    // Whatever comes after those has others in it.
                    some.1 |= !to.is_ascii();
                    self.at -= usize::from(!plain);
                }
                c => {
                    some = some.and(Letters::of(c));
                    now = Some(c);
                }
            }
            before = now;
        }
        Some(if !plain {
            Letters::ALL
        } else if not {
            some.others()
        } else {
            some
        })
    }

    /// How often the piece before matches: whether that is at least once, whether it is not written
    /// out, and whether the piece gives nothing back.
    fn times(&mut self) -> Option<(bool, bool, bool)> {
        let mut varies = true;
        let least = match self.peek() {
            Some('?' | '*') => false,
            Some('+') => true,
            Some('{') => {
                let mut digits = String::new();
                self.at += 1;
                while let Some(c) = self.next().filter(|c| *c != '}') {
                    digits.push(c);
                }
                self.at -= 1;
                varies = digits.contains(',');
                digits.split(',').next()?.trim().parse::<u32>().ok()? > 0
            }
            _ => return Some((true, false, false)),
        };
        self.at += 1;
        let keeps = self.peek() == Some('+');
        if keeps || self.peek() == Some('?') {
            self.at += 1;
        }
        Some((least, varies, keeps))
    }
}

/// Whether a text of the program, which puts its patterns together, looks around in one or back at
/// what it has found.
pub fn around(p: &Closed) -> bool {
    const SIGNS: [&str; 6] = ["(?=", "(?!", "(?<=", "(?<!", "(?>", "\\k<"];
    let mut found = false;
    let mut see = |e: &Expr| {
        found |= matches!(&e.kind, ExprKind::Str(s) if SIGNS.iter().any(|sign| s.contains(sign)));
    };
    for m in p.methods.values() {
        walk(m.body.as_deref().unwrap_or_default(), &mut see, &mut |_| {});
    }
    let constants = p.classes.values().flat_map(|c| &c.constants).flat_map(|c| &c.args);
    let first = p.statics.iter().filter_map(|s| s.init.as_ref());
    constants.chain(first).for_each(|e| walk_expr(e, &mut see, &mut |_| {}));
    found
}

#[cfg(test)]
mod tests {
    use super::Pattern;
    use std::collections::BTreeSet;

    fn sure(text: &str, missing: &[usize]) -> Vec<usize> {
        let missing: BTreeSet<usize> = missing.iter().copied().collect();
        Pattern::read(text).unwrap().sure(&missing).into_iter().collect()
    }

    #[test]
    fn knows_the_parts_that_are_always_there() {
        assert_eq!(sure(r"(\w+)=(\d+)(;.*)?", &[]), [1, 2]);
        assert_eq!(sure(r"((a)|(b))x", &[]), [1]);
        assert_eq!(sure(r"(?:(a)|b)(c){0,2}(d){1,}", &[]), [3]);
        assert!(sure(r"(a)|(b)", &[]).is_empty());
        assert_eq!(sure(r"(?i)[(](x)\)", &[]), [1]);
        assert_eq!(sure(r"\s*(?:(a)|(b)|(c))", &[1, 2]), [3]);
        assert!(sure(r"\s*(?:(a)|(b)|(c)|d)", &[1, 2]).is_empty());
    }

    #[test]
    fn tells_what_matches_nothing() {
        let sometimes = |t: &str| Pattern::read(t).unwrap().sometimes_empty();
        for t in ["a*", r"\s*", "(a|)", "x{0,3}", "^a?"] {
            assert!(sometimes(t), "{t}");
        }
        for t in ["a+", "^-|-$", "(?m)^", r"\b", r"\s*,\s*", "a{2}?"] {
            assert!(!sometimes(t), "{t}");
        }
    }

    #[test]
    fn leaves_what_rust_does_not_have() {
        for t in [r"\Ga", "(?x)a b", "(a"] {
            assert!(Pattern::read(t).is_none(), "{t}");
        }
        for t in ["(?=a)", "(?<!a)b", r"(a)\1", "a++a", r"(?<q>['\x22]).*?\k<q>"] {
            assert!(Pattern::read(t).unwrap().fancy, "{t}");
        }
        assert!(!Pattern::read(r"(?<year>\d+)-(a|b)+?").unwrap().fancy);
        assert!(Pattern::read("(?=a)").unwrap().empty());
        assert_eq!(sure(r"(?=(a))(b)\2", &[]), [2]);
        assert_eq!(Pattern::read("(?<year>x)(y)").unwrap().parts, [Some("year".to_string()), None]);
    }

    #[test]
    fn knows_when_nothing_could_be_given_back() {
        for t in [
            "a++",
            "a*+b",
            r"\d++\.\d*+",
            r#""[^"]*+""#,
            r"^/(?>(?>\.\.?/)+)",
            r"(?>\w+)\s",
            "(?>ab|cd)x",
            "(?>[a-f]{2,4}+)[g-z]",
            "(?:x[0-9]++)*",
            "(?>a)a",
            "^(?:[^%]|%[0-9A-F]{2})*+$",
        ] {
            assert!(!Pattern::read(t).unwrap().fancy, "{t}");
        }
        for t in [
            "a++a",
            r"\w++\d",
            r".*+x",
            "(?>a|ab)c",
            r"(?>\w+)\b",
            "(?:a[ab]++)*",
            "(?>[a-f]+)[^x]",
            "x?+x",
            "(?>(a*)*)b",
            r"[\w&&[^a]]++-",
            "(?i)[a-c]++C",
            r"(?m)\s++$",
        ] {
            assert!(Pattern::read(t).unwrap().keeps, "{t}");
        }
    }
}
