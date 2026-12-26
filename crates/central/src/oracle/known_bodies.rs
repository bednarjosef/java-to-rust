//! The functions of a large program that rustc need not look at again. What it has to say about one
//! follows from the function's own text and from what it names: the heads of other functions, types,
//! fields and constants. Where all of that is as it was when rustc had nothing against it, its body
//! is left blank for the next check. That is a guess as to what a function depends on, if a careful
//! one, and so a text only counts as accepted once rustc has seen all of it.

use hashbrown::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

/// How long a text is of which rustc only looks at what it does not know.
pub const LARGE: usize = 200_000;

/// The functions that rustc had nothing against, each by a number for all that it depends on, and
/// those that it had something against all the same.
#[derive(Default)]
pub struct Accepted {
    fine: HashSet<u64>,
    wrong: HashSet<u64>,
}

/// A text for rustc to look at.
pub struct Look {
    /// The text without the bodies that are spared, all of it in the same places. `None` if that is
    /// all of it.
    pub text: Option<String>,
    /// The other functions, and what they depend on.
    open: Vec<(Range<usize>, u64)>,
    /// How much of the text the bodies are that are spared.
    pub spared: usize,
}

impl Look {
    /// Whether the place is in a function that is looked at.
    pub fn has(&self, at: usize) -> bool {
        self.open.iter().any(|(all, _)| all.contains(&at))
    }
}

impl Accepted {
    /// The text as rustc has to look at it now, or all of it.
    pub fn look(&self, main: &str, support: &str, all: bool) -> Look {
        let mut look = Look { text: None, open: Vec::new(), spared: 0 };
        let Some(program) = Program::read(main, support) else { return look };
        let mut spared = Vec::new();
        for (f, on) in program.functions.iter().zip(program.depends()) {
            if all || !f.can_be_blank || !self.fine.contains(&on) {
                look.open.push((f.all.clone(), on));
            } else {
                spared.push(f);
            }
        }
        if spared.is_empty() {
            return look;
        }
        let mut bytes = main.as_bytes().to_vec();
        let named = program.named(&spared);
        for f in spared {
            let gone = !f.stays && !named.contains(f.name);
            let part = if gone { program.with_words(f) } else { f.body.clone() };
            let blank = &mut bytes[part];
            blank.iter_mut().filter(|c| **c != b'\n').for_each(|c| *c = b' ');
            if gone {
                look.spared += blank.len();
                continue;
            }
            // No line ends within the first of what is there: it goes to the first place with room.
            look.spared += blank.len();
            let room = blank.windows(NOTHING.len()).position(|w| !w.contains(&b'\n')).unwrap_or(0);
            blank[room..room + NOTHING.len()].copy_from_slice(NOTHING);
        }
        look.text = String::from_utf8(bytes).ok().filter(|t| !t.is_empty());
        look
    }

    /// Takes in what rustc said of the text: the places of each complaint, the first of which it is
    /// about, or `None` if rustc did not get as far as to look at everything.
    pub fn learn(&mut self, look: &Look, complaints: Option<&[Vec<usize>]>) {
        let Some(complaints) = complaints else { return };
        let around = |at: usize| look.open.iter().position(|(all, _)| all.contains(&at));
        let mut named: HashSet<usize> = HashSet::new();
        let mut outside = false;
        for places in complaints {
            named.extend(places.iter().filter_map(|at| around(*at)));
            match places.first().and_then(|at| around(*at)) {
                Some(f) => {
                    let on = look.open[f].1;
                    self.fine.remove(&on);
                    self.wrong.insert(on);
                }
                None => outside = true,
            }
        }
        if outside {
            return;
        }
        let fine = look.open.iter().enumerate().filter(|(i, _)| !named.contains(i)).map(|(_, f)| f.1);
        let fine = fine.filter(|on| !self.wrong.contains(on));
        self.fine.extend(fine);
    }
}

/// Where the functions of the text are and what they are called, each after the type that it is of. A
/// text whose braces match has them, also where one of them is not what Rust understands.
pub fn functions(text: &str) -> Vec<(Range<usize>, String)> {
    let mut p = Program { text, ..Program::default() };
    p.tokens = tokens(text).unwrap_or_default();
    if p.items(0, p.tokens.len(), "") != Some(p.tokens.len()) {
        return Vec::new();
    }
    let place = |f: &Function| {
        let mut at = f.tokens.clone().find(|i| p.word(*i) == "fn")?;
        let name = format!("{}::{}", f.of, p.word(at + 1));
        while at > f.tokens.start && ["async", "const", "unsafe"].contains(&p.word(at - 1)) {
            at -= 1;
        }
        Some((p.tokens[at].start..f.all.end, name))
    };
    p.functions.iter().filter_map(place).collect()
}

/// What does for any body.
const NOTHING: &[u8] = b"loop{}";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// A name, a word of the language, a number or a lifetime.
    Word,
    /// A text or a character.
    Text,
    Sign(u8),
}

#[derive(Clone, Copy)]
struct Token {
    kind: Kind,
    start: usize,
    end: usize,
}

/// Some of the tokens: the first, and the one after the last.
type Part = (usize, usize);

struct Function<'t> {
    /// From its first word to its end, and what is between its braces.
    all: Range<usize>,
    body: Range<usize>,
    /// The same as the first, in tokens.
    tokens: Range<usize>,
    name: &'t str,
    /// The type whose function it is, or nothing.
    of: &'t str,
    /// It is of a trait, which has it whether something calls it or not.
    stays: bool,
    can_be_blank: bool,
}

/// What is said of something where it is defined.
struct Said<'t> {
    own: u64,
    /// The words of that.
    words: Vec<&'t str>,
}

#[derive(Default)]
struct Program<'t> {
    functions: Vec<Function<'t>>,
    /// By their names: functions, fields, constants, kinds of an enum.
    names: HashMap<&'t str, Vec<Said<'t>>>,
    /// Those that belong to a type, by that, too: where they are among the ones of the name.
    of_types: HashMap<(&'t str, &'t str), Vec<usize>>,
    types: HashMap<&'t str, Vec<Said<'t>>>,
    /// What the fields of a type are called.
    fields: HashMap<&'t str, u64>,
    traits: HashSet<&'t str>,
    /// The words of the support library, if it names something of the program's.
    called: HashSet<&'t str>,
    /// Whether these are the functions of a trait.
    in_trait: bool,
    /// What all of the program depends on, such as the modules that it has.
    everywhere: u64,
    tokens: Vec<Token>,
    text: &'t str,
}

/// The start of what a type is defined as, or a function.
const BEFORE: [&str; 6] = ["pub", "unsafe", "async", "extern", "default", "crate"];

/// Those of Rust's library whose methods a program calls.
const TRAITS: [&str; 10] =
    ["Any", "BufRead", "FromIterator", "FromStr", "Hash", "Hasher", "Read", "Seek", "Write", "_"];

impl<'t> Program<'t> {
    fn read(main: &'t str, support: &'t str) -> Option<Program<'t>> {
        let mut out = Program::default();
        for text in [support, main] {
            out.functions.clear();
            (out.text, out.tokens) = (text, tokens(text)?);
            let end = out.tokens.len();
            out.items(0, end, "").filter(|n| *n == end)?;
            if text == support && ["crate::", "super::"].iter().any(|way| text.contains(way)) {
                out.called = (0..end).map(|i| out.word(i)).collect();
            }
        }
        Some(out)
    }

    fn word(&self, i: usize) -> &'t str {
        let Some(t) = self.tokens.get(i).filter(|t| t.kind == Kind::Word) else { return "" };
        &self.text[t.start..t.end]
    }

    fn is(&self, i: usize, sign: u8) -> bool {
        self.tokens.get(i).is_some_and(|t| t.kind == Kind::Sign(sign))
    }

    /// The first place from `i` on, in no brackets, where one of the signs is.
    fn next(&self, mut i: usize, end: usize, signs: &[u8]) -> Option<usize> {
        let mut depth = 0usize;
        while i < end {
            if let Kind::Sign(c) = self.tokens[i].kind {
                if depth == 0 && signs.contains(&c) {
                    return Some(i);
                }
                match c {
                    b'(' | b'[' | b'{' => depth += 1,
                    b')' | b']' | b'}' => depth = depth.checked_sub(1)?,
                    _ => {}
                }
            }
            i += 1;
        }
        None
    }

    /// Where the bracket ends that is open at `i`.
    fn close(&self, i: usize, end: usize) -> Option<usize> {
        let sign = match self.tokens[i].kind {
            Kind::Sign(b'(') => b')',
            Kind::Sign(b'[') => b']',
            Kind::Sign(b'{') => b'}',
            _ => return None,
        };
        self.next(i + 1, end, &[sign])
    }

    fn hash(&self, parts: &[Part]) -> u64 {
        let mut h = DefaultHasher::new();
        for t in parts.iter().flat_map(|p| &self.tokens[p.0..p.1]) {
            self.text[t.start..t.end].hash(&mut h);
        }
        h.finish()
    }

    fn said(&self, parts: &[Part]) -> Said<'t> {
        let words = parts.iter().flat_map(|p| p.0..p.1).map(|i| self.word(i)).filter(|w| !w.is_empty());
        Said { own: self.hash(parts), words: words.collect() }
    }

    fn name(&mut self, of: &'t str, name: &'t str, parts: &[Part]) {
        let mut said = self.said(parts);
        if said.words.contains(&"Self") {
            said.words.push(of);
        }
        let all = self.names.entry(name).or_default();
        all.push(said);
        let last = all.len() - 1;
        if !of.is_empty() {
            self.of_types.entry((of, name)).or_default().push(last);
        }
    }

    /// Reads the items up to the end, or up to the brace that closes what they are in. `None` if
    /// there is something that it does not know.
    fn items(&mut self, mut i: usize, end: usize, of: &'t str) -> Option<usize> {
        while i < end && !self.is(i, b'}') {
            let start = i;
            while self.is(i, b'#') {
                let open = if self.is(i + 1, b'!') { i + 2 } else { i + 1 };
                i = self.close(open, end)? + 1;
            }
            while BEFORE.contains(&self.word(i)) || self.word(i) == "const" && self.word(i + 1) == "fn" {
                i += 1;
                if self.is(i, b'(') {
                    i = self.close(i, end)? + 1;
                } else if self.tokens.get(i)?.kind == Kind::Text {
                    i += 1;
                }
            }
            i = match self.word(i) {
                "fn" => self.function(start, i, end, of)?,
                "struct" | "enum" => self.defined(start, i, end)?,
                "impl" => {
                    let open = self.next(i, end, b"{")?;
                    let of = self.head(start, i, open);
                    self.in_trait = (i..open).any(|n| self.word(n) == "for");
                    let last = self.items(open + 1, end, of).filter(|n| self.is(*n, b'}'))?;
                    self.in_trait = false;
                    last + 1
                }
                "trait" => {
                    let open = self.next(i, end, b"{")?;
                    let said = self.said(&[(start, open)]);
                    let name = self.word(i + 1);
                    self.traits.insert(name);
                    self.types.entry(name).or_default().push(said);
                    self.in_trait = true;
                    let last = self.items(open + 1, end, name).filter(|n| self.is(*n, b'}'))?;
                    self.in_trait = false;
                    last + 1
                }
                "const" | "static" | "type" => {
                    let name = if self.word(i + 1) == "mut" { self.word(i + 2) } else { self.word(i + 1) };
                    let last = self.next(i, end, b";")? + 1;
                    if self.word(i) == "type" && of.is_empty() {
                        let said = self.said(&[(start, last)]);
                        self.types.entry(name).or_default().push(said);
                    } else {
                        self.name(of, name, &[(start, last)]);
                    }
                    last
                }
                "use" => {
                    let last = self.next(i, end, b";")?;
                    self.used(i + 1, last, self.hash(&[(start, i)]), "")?;
                    last + 1
                }
                "mod" => {
                    // Nothing else within the text.
                    let last = self.next(i, end, b";{").filter(|n| self.is(*n, b';'))?;
                    self.everywhere = self.everywhere.rotate_left(5) ^ self.hash(&[(start, last + 1)]);
                    last + 1
                }
                "macro_rules" => {
                    let open = self.next(i, end, b"{")?;
                    let last = self.close(open, end)?;
                    self.everywhere = self.everywhere.rotate_left(5) ^ self.hash(&[(start, last)]);
                    last + 1
                }
                _ => return None,
            };
        }
        Some(i)
    }

    /// What a `use` brings into the text, with a number for the way to it. A name matters to whoever
    /// says it, but the methods of a trait can be called by anyone.
    fn used(&mut self, mut i: usize, end: usize, way: u64, of: &'t str) -> Option<()> {
        while i < end {
            let last = self.next(i, end, b",").unwrap_or(end);
            let open = self.next(i, last, b"{").unwrap_or(last);
            let mut h = DefaultHasher::new();
            (way, self.hash(&[(i, open)])).hash(&mut h);
            if open < last {
                self.used(open + 1, self.close(open, last)?, h.finish(), self.word(open.saturating_sub(3)))?;
            } else if last > i {
                let name = Some(self.word(last - 1)).filter(|n| *n != "self").unwrap_or(of);
                if name.is_empty() || TRAITS.contains(&name) || self.traits.contains(name) {
                    self.everywhere = self.everywhere.rotate_left(5) ^ h.finish();
                } else {
                    let said = Said { own: h.finish(), words: Vec::new() };
                    self.names.entry(name).or_default().push(said);
                }
            }
            i = last + 1;
        }
        Some(())
    }

    /// A function whose first token is at `start`, and whose `fn` is at `i`.
    fn function(&mut self, start: usize, i: usize, end: usize, of: &'t str) -> Option<usize> {
        let name = self.word(i + 1);
        let open = self.next(i, end, b"{;")?;
        if self.is(open, b';') {
            self.name(of, name, &[(start, open)]);
            return Some(open + 1);
        }
        let close = self.close(open, end)?;
        let given = if self.is(i + 2, b'<') { self.after_generics(i + 2, open) } else { i + 2 };
        let given = self.close(given, open)?;
        let shown = (given..open).any(|n| self.word(n) == "impl");
        // What is evaluated by the compiler, or has a type that only the body says.
        let open_to_all = shown || (start..i).any(|n| self.word(n) == "const");
        let more = ["impl", "struct", "enum", "trait", "macro_rules", "static", "spawn"];
        let alone = !(open..close).any(|n| more.contains(&self.word(n)));
        let head = (start, if open_to_all { close } else { open });
        self.name(of, name, &[head]);
        let body = self.tokens[open].end..self.tokens[close].start;
        let one_line = |c: &[u8]| !c.contains(&b'\n');
        let room = self.text.as_bytes()[body.clone()].windows(NOTHING.len()).any(one_line);
        self.functions.push(Function {
            all: self.tokens[start].start..self.tokens[close].end,
            body,
            tokens: start..close + 1,
            name,
            of,
            stays: self.in_trait || name == "main",
            can_be_blank: alone && !open_to_all && room,
        });
        Some(close + 1)
    }

    /// The type that an `impl` is of, which depends on its head, as does the trait.
    fn head(&mut self, start: usize, i: usize, open: usize) -> &'t str {
        let after = (i..open).find(|n| self.word(*n) == "for" && !self.is(n + 1, b'<'));
        let of = after.map_or_else(
            || if self.is(i + 1, b'<') { self.after_generics(i + 1, open) } else { i + 1 },
            |n| n + 1,
        );
        // The last part of the way to it, `fmt::Error`, without what it is lent as.
        let mut at =
            (of..open).find(|n| !self.word(*n).is_empty() && !self.word(*n).starts_with('\'')).unwrap_or(of);
        while self.is(at + 1, b':') && self.is(at + 2, b':') && !self.word(at + 3).is_empty() {
            at += 3;
        }
        let name = self.word(at);
        if after.is_some() || !(i + 1..open).eq(at..at + 1) {
            let said = self.said(&[(start, open)]);
            self.types.entry(name).or_default().push(said);
        }
        name
    }

    fn after_generics(&self, i: usize, end: usize) -> usize {
        let mut depth = 0;
        for n in i..end {
            match self.tokens[n].kind {
                Kind::Sign(b'<') => depth += 1,
                Kind::Sign(b'>') if !self.is(n - 1, b'-') => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return n + 1;
            }
        }
        i
    }

    /// A struct or an enum.
    fn defined(&mut self, start: usize, i: usize, end: usize) -> Option<usize> {
        let name = self.word(i + 1);
        let open = self.next(i, end, b"{(;")?;
        if !self.is(open, b'{') {
            let last = self.next(open, end, b";")?;
            let said = self.said(&[(start, last)]);
            self.types.entry(name).or_default().push(said);
            return Some(last + 1);
        }
        let close = self.close(open, end)?;
        // An enum's kinds are a part of what it is: a `match` has to have them all.
        let mut heads = vec![(start, open)];
        if self.word(i) == "enum" {
            let mut at = open + 1;
            while at < close {
                let last = self.next(at, close, b",").unwrap_or(close);
                let first = self.after_marks(at, last)?;
                let kind = self.word(first);
                heads.push((at, first + 1));
                self.name(name, kind, &[(first, last)]);
                if self.is(first + 1, b'{') {
                    self.fields(kind, first + 2, last)?;
                }
                at = last + 1;
            }
        } else {
            self.fields(name, open + 1, close)?;
        }
        let said = self.said(&heads);
        self.types.entry(name).or_default().push(said);
        Some(close + 1)
    }

    /// The place after the attributes.
    fn after_marks(&self, mut i: usize, end: usize) -> Option<usize> {
        while self.is(i, b'#') {
            i = self.close(i + 1, end)? + 1;
        }
        Some(i)
    }

    fn fields(&mut self, of: &'t str, mut i: usize, end: usize) -> Option<()> {
        let mut h = DefaultHasher::new();
        self.fields.get(of).hash(&mut h);
        while i < end && !self.is(i, b'}') {
            let last = self.after_type(i, end);
            let mut first = self.after_marks(i, last)?;
            if self.word(first) == "pub" {
                first += 1;
                if self.is(first, b'(') {
                    first = self.close(first, last)? + 1;
                }
            }
            let name = self.word(first);
            name.hash(&mut h);
            self.name("", name, &[(i, last)]);
            i = last + 1;
        }
        self.fields.insert(of, h.finish());
        Some(())
    }

    /// Where the comma is that ends a field, which is not one of those between `<` and `>`.
    fn after_type(&self, mut i: usize, end: usize) -> usize {
        let mut depth = 0i32;
        while i < end {
            match self.tokens[i].kind {
                Kind::Sign(b'(' | b'[' | b'{' | b'<') => depth += 1,
                Kind::Sign(b'>') if self.is(i - 1, b'-') => {}
                Kind::Sign(b')' | b']' | b'}' | b'>') => depth -= 1,
                Kind::Sign(b',') if depth == 0 => return i,
                _ => {}
            }
            if depth < 0 {
                return i;
            }
            i += 1;
        }
        end
    }

    /// All that is said of the types which these words lead to.
    fn types(&self, words: &mut Vec<&'t str>, h: &mut DefaultHasher) {
        let mut seen: HashSet<&str> = HashSet::new();
        while let Some(word) = words.pop() {
            if let Some(all) = self.types.get(word)
                && seen.insert(word)
            {
                for said in all {
                    said.own.hash(h);
                    words.extend(&said.words);
                }
            }
        }
    }

    /// The words of the program without the functions that are spared.
    fn named(&self, spared: &[&Function<'t>]) -> HashSet<&'t str> {
        let mut out = self.called.clone();
        let mut from = 0;
        let last = self.tokens.len()..self.tokens.len();
        for f in spared.iter().map(|f| &f.tokens).chain([&last]) {
            out.extend((from..f.start).map(|i| self.word(i)));
            from = f.end;
        }
        out
    }

    /// The function with what is said of it before it: that says nothing without it.
    fn with_words(&self, f: &Function) -> Range<usize> {
        let mut start = f.all.start;
        while let Some(before) = self.text[..start].trim_end_matches([' ', '\t']).strip_suffix('\n') {
            let line = before.rfind('\n').map_or(0, |n| n + 1);
            if !before[line..].trim_start().starts_with("///") {
                break;
            }
            start = line;
        }
        start..f.all.end
    }

    /// A number for all that each function depends on.
    fn depends(&self) -> Vec<u64> {
        let of_said = |some: &mut dyn Iterator<Item = &Said<'t>>| {
            let mut h = DefaultHasher::new();
            let mut words = Vec::new();
            for said in some {
                said.own.hash(&mut h);
                words.extend(&said.words);
            }
            self.types(&mut words, &mut h);
            h.finish()
        };
        let names: HashMap<&str, u64> =
            self.names.iter().map(|(name, all)| (*name, of_said(&mut all.iter()))).collect();
        let of_types: HashMap<(&str, &str), u64> = self
            .of_types
            .iter()
            .map(|(k, all)| (*k, of_said(&mut all.iter().map(|n| &self.names[k.1][*n]))))
            .collect();
        let types: HashMap<&str, u64> = self
            .types
            .keys()
            .map(|name| {
                let mut h = DefaultHasher::new();
                self.types(&mut vec![*name], &mut h);
                (*name, h.finish())
            })
            .collect();
        let of_function = |f: &Function<'t>| {
            let mut h = DefaultHasher::new();
            (self.everywhere, f.of, types.get(f.of), self.hash(&[(f.tokens.start, f.tokens.end)]))
                .hash(&mut h);
            let mut seen: HashSet<(&str, &str)> = HashSet::new();
            let own = |word: &'t str| if word == "Self" { f.of } else { word };
            for i in f.tokens.clone() {
                let word = own(self.word(i));
                if word.is_empty() {
                    let t = self.tokens[i];
                    let said = &self.text[t.start..t.end];
                    if t.kind == Kind::Text && said.contains('{') {
                        for word in said.split(|c: char| !c.is_alphanumeric() && c != '_') {
                            names.get(word).hash(&mut h);
                        }
                    }
                    continue;
                }
                let of = if i > 3 && self.is(i - 1, b':') && self.is(i - 2, b':') {
                    own(self.word(i - 3))
                } else {
                    ""
                };
                if !seen.insert((of, word)) {
                    continue;
                }
                match of_types.get(&(of, word)) {
                    Some(on) => on.hash(&mut h),
                    None => (names.get(word), types.get(word)).hash(&mut h),
                }
                // One that is written out has all of its fields.
                if self.is(i + 1, b'{') {
                    self.fields.get(word).hash(&mut h);
                }
            }
            h.finish()
        };
        self.functions.iter().map(of_function).collect()
    }
}

/// The parts of the text, without its comments. `None` if it was not understood.
fn tokens(text: &str) -> Option<Vec<Token>> {
    let bytes = text.as_bytes();
    let is_name = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80;
    let mut out = Vec::with_capacity(bytes.len() / 4);
    let mut at = 0;
    while let Some(&c) = bytes.get(at) {
        let start = at;
        let kind = match c {
            b' ' | b'\n' | b'\t' | b'\r' => {
                at += 1;
                continue;
            }
            b'/' if bytes.get(at + 1) == Some(&b'/') => {
                at = text[at..].find('\n').map_or(text.len(), |n| at + n);
                continue;
            }
            b'/' if bytes.get(at + 1) == Some(&b'*') => {
                at += 2 + text[at + 2..].find("*/")? + 2;
                continue;
            }
            b'"' => {
                at = quoted(bytes, at)?;
                Kind::Text
            }
            b'\'' => {
                let one = text[at + 1..].chars().next()?;
                if one == '\\' {
                    at += 3 + text[at + 3..].find('\'')? + 1;
                    Kind::Text
                } else if bytes.get(at + 1 + one.len_utf8()) == Some(&b'\'') {
                    at += 1 + one.len_utf8() + 1;
                    Kind::Text
                } else {
                    at += 1;
                    while bytes.get(at).is_some_and(|c| is_name(*c)) {
                        at += 1;
                    }
                    Kind::Word
                }
            }
            c if is_name(c) => {
                while bytes.get(at).is_some_and(|c| is_name(*c)) {
                    at += 1;
                }
                let word = &text[start..at];
                let rest = &text[at..];
                let marks = rest.len() - rest.trim_start_matches('#').len();
                match word {
                    "r" | "br" | "cr" if rest[marks..].starts_with('"') => {
                        let end = format!("\"{}", "#".repeat(marks));
                        at += marks + 1 + rest[marks + 1..].find(&end)? + end.len();
                        Kind::Text
                    }
                    "b" | "c" if rest.starts_with('"') => {
                        at = quoted(bytes, at)?;
                        Kind::Text
                    }
                    _ => Kind::Word,
                }
            }
            c => {
                at += 1;
                Kind::Sign(c)
            }
        };
        out.push(Token { kind, start, end: at });
    }
    Some(out)
}

/// Where the text ends whose first quote is at the place.
fn quoted(bytes: &[u8], mut at: usize) -> Option<usize> {
    at += 1;
    while *bytes.get(at)? != b'"' {
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    Some(at + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "use std::fmt;\n\
        #[derive(Clone)]\nstruct Unit { /*~3~*/name: String, at: Place }\n\
        #[derive(Clone, Copy)]\nstruct Place(i32);\n\
        enum Order { Go { to: Place }, Wait }\n\
        const FAR: i32 = 9;\n\
        fn name(unit: &Unit) -> String { unit.name.clone() }\n\
        fn place(unit: &Unit) -> Place { unit.at }\n\
        /// How far it is.\nfn far(place: Place) -> bool { place.0 > FAR }\n\
        impl Order {\n    fn new(unit: &Unit) -> Order {\n        if far(place(unit)) { Self::Wait } else { Order::Go { to: place(unit) } }\n    }\n\
        \n    fn ends(&self) -> bool { matches!(self, Self::Wait) }\n}\n\
        fn numbers(n: i32) -> impl Iterator<Item = i32> { (0..n).map(|i| i * 2) }\n\
        fn main() { println!(\"{}\", Order::new(&Unit { name: String::new(), at: Place(1) }).ends()); }\n";

    /// The functions that rustc looks at in the text once it has accepted the one above.
    fn open(text: &str) -> Vec<String> {
        let mut known = Accepted::default();
        let first = known.look(TEXT, "", false);
        assert!(first.text.is_none());
        known.learn(&first, Some(&[]));
        let look = known.look(text, "", false);
        let less = look.text.as_deref().unwrap_or(text);
        assert_eq!(less.len(), text.len());
        let name = |at: &Range<usize>| {
            let said = &less[at.clone()];
            assert_eq!(said, &text[at.clone()]);
            said[said.find("fn ").unwrap() + 3..].split('(').next().unwrap().to_string()
        };
        // The one whose type its body says is always there.
        look.open.iter().map(|(at, _)| name(at)).filter(|n| n != "numbers").collect()
    }
    #[test]
    fn what_is_known_is_left_out() {
        assert!(open(TEXT).is_empty());
        assert!(open(&TEXT.replace("~3~", "~1234~")).is_empty());
        assert!(open(&format!("use std::mem::{{replace, take as taken}};\n{TEXT}")).is_empty());
        assert_eq!(open(&TEXT.replace("place.0 > FAR", "place.0 >= FAR")), ["far"]);
    }

    #[test]
    fn what_nobody_names_is_gone() {
        let mut known = Accepted::default();
        known.learn(&known.look(TEXT, "", false), Some(&[]));
        let less = |support: &str| known.look(TEXT, support, false).text.unwrap();
        let there = |text: &str| -> Vec<String> {
            let after = text.split("fn ").skip(1);
            after.map(|t| t.split('(').next().unwrap().to_string()).collect()
        };
        // A field is called `name`, too.
        assert_eq!(there(&less("")), ["name", "numbers", "main"]);
        assert!(!less("").contains("How far"));
        assert_eq!(there(&less("fn from() { crate::far(1); }")), ["name", "far", "numbers", "main"]);
        assert_eq!(there(&less("fn from() { far(1); }")), ["name", "numbers", "main"]);
    }

    #[test]
    fn what_names_something_else_is_not() {
        assert_eq!(open(&TEXT.replace("fn far(place: Place)", "fn far(place: &Place)")), ["far", "new"]);
        assert_eq!(open(&TEXT.replace("FAR: i32", "FAR: i64")), ["far"]);
        // Who only has the object does without that.
        assert_eq!(open(&TEXT.replace("name: String,", "name: Box<str>,")), ["name", "main"]);
        assert_eq!(open(&TEXT.replace("Wait }", "Wait, Stay }")), ["new", "ends", "main"]);
        // What a copy of can be made is another matter for all that get one.
        let owned = TEXT.replace("#[derive(Clone, Copy)]", "#[derive(Clone)]");
        assert_eq!(open(&owned), ["place", "far", "new", "main"]);
        assert_eq!(open(&format!("use std::mem::{{self, far}};\n{TEXT}")), ["far", "new"]);
        // Anyone can call the methods of a trait.
        assert_eq!(open(&format!("use std::fmt::Write;\n{TEXT}")).len(), 6);
    }

    #[test]
    fn what_rustc_refuses_is_looked_at_again() {
        let mut known = Accepted::default();
        let look = known.look(TEXT, "", false);
        let at = TEXT.find("place.0 >").unwrap();
        known.learn(&look, Some(&[vec![at]]));
        let again = known.look(TEXT, "", false);
        assert!(again.has(at) && !again.has(TEXT.find("unit.at }").unwrap()));
        // One whose errors are not all known says nothing about the rest.
        let mut known = Accepted::default();
        known.learn(&look, None);
        assert!(known.look(TEXT, "", false).text.is_none());
    }
}
