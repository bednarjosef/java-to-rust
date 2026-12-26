//! What a pattern of a text says: which of its parts are there whenever it matches, and whether it
//! can match nothing at all.

use std::collections::BTreeSet;

/// A pattern: the ways in which it can match, each a row of pieces.
#[derive(Debug)]
pub struct Pattern {
    ways: Ways,
    /// The names of its parts in brackets, from the first on.
    pub parts: Vec<Option<String>>,
    /// Whether it looks around, goes back to what a part matched, or gives nothing back: that is more
    /// than the crate `regex` does.
    pub fancy: bool,
}

type Ways = Vec<Vec<Piece>>;

#[derive(Debug)]
struct Piece {
    /// It matches at least once.
    least: bool,
    what: What,
}

#[derive(Debug)]
enum What {
    /// Some character.
    One,
    /// A place between characters.
    Between,
    /// What is in brackets, with its number if a program can ask for it.
    Group(Option<usize>, Ways),
}

impl Pattern {
    /// None if the pattern has something in it that Rust's patterns do not have.
    pub fn read(text: &str) -> Option<Pattern> {
        let mut r = Reader { chars: text.chars().collect(), at: 0, parts: Vec::new(), fancy: false };
        let ways = r.ways()?;
        (r.at == r.chars.len()).then_some(Pattern { ways, parts: r.parts, fancy: r.fancy })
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
            let What::Group(number, within) = &piece.what else { continue };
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
                What::One => false,
                What::Between => true,
                What::Group(_, within) => empty(within),
            }
    };
    ways.iter().any(|way| way.iter().all(nothing))
}

fn full(ways: &Ways) -> bool {
    ways.iter().flatten().any(|p| match &p.what {
        What::One => true,
        What::Between => false,
        What::Group(_, within) => full(within),
    })
}

struct Reader {
    chars: Vec<char>,
    at: usize,
    parts: Vec<Option<String>>,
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
                '^' | '$' => What::Between,
                '(' => match self.group()? {
                    Some(group) => group,
                    None => continue,
                },
                '[' => {
                    self.class()?;
                    What::One
                }
                '\\' => match self.next()? {
                    'b' | 'B' | 'A' | 'z' => What::Between,
                    'G' | 'Z' => return None,
                    c @ ('k' | '1'..='9') => {
                        if c == 'k' {
                            while self.next()? != '>' {}
                        }
                        self.fancy = true;
                        // What the part matched can be nothing.
                        let least = self.least()?;
                        let again = What::Group(None, vec![vec![Piece { least: false, what: What::One }]]);
                        out.last_mut().expect("there is one").push(Piece { least, what: again });
                        continue;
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
                        if some { What::One } else { What::Between }
                    }
                    'p' | 'P' if self.peek() == Some('{') => {
                        while self.next()? != '}' {}
                        What::One
                    }
                    _ => What::One,
                },
                _ => What::One,
            };
            let least = self.least()?;
            out.last_mut().expect("there is one").push(Piece { least, what });
        }
        Some(out)
    }

    /// What follows an open bracket. The inner None is for options, such as `(?i)`.
    fn group(&mut self) -> Option<Option<What>> {
        let mut number = None;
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
                    self.fancy = true;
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
                        'i' | 'm' | 's' | 'u' | '-' => {}
                        _ => return None,
                    }
                },
            }
        } else {
            self.parts.push(None);
            number = Some(self.parts.len());
        }
        let within = self.ways()?;
        (self.next() == Some(')')).then_some(Some(What::Group(number, within)))
    }

    /// The rest of a look at what comes next, or before.
    fn around(&mut self) -> Option<Option<What>> {
        self.at += 1;
        self.fancy = true;
        self.ways()?;
        (self.next() == Some(')')).then_some(Some(What::Between))
    }

    /// The rest of a class of characters.
    fn class(&mut self) -> Option<()> {
        let mut depth = 1;
        while depth > 0 {
            match self.next()? {
                '\\' => self.at += 1,
                '[' => depth += 1,
                ']' => depth -= 1,
                _ => {}
            }
        }
        Some(())
    }

    /// How often the piece before matches: whether that is at least once.
    fn least(&mut self) -> Option<bool> {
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
                digits.split(',').next()?.trim().parse::<u32>().ok()? > 0
            }
            _ => return Some(true),
        };
        self.at += 1;
        match self.peek() {
            Some('?') => self.at += 1,
            // It takes all that it can, and gives nothing back.
            Some('+') => {
                self.at += 1;
                self.fancy = true;
            }
            _ => {}
        }
        Some(least)
    }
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
        for t in ["(?=a)", "(?<!a)b", r"(a)\1", "a++", "(?>a)", r"(?<q>['\x22]).*?\k<q>"] {
            assert!(Pattern::read(t).unwrap().fancy, "{t}");
        }
        assert!(!Pattern::read(r"(?<year>\d+)-(a|b)+?").unwrap().fancy);
        assert!(Pattern::read("(?=a)").unwrap().empty());
        assert_eq!(sure(r"(?=(a))(b)\2", &[]), [2]);
        assert_eq!(Pattern::read("(?<year>x)(y)").unwrap().parts, [Some("year".to_string()), None]);
    }
}
