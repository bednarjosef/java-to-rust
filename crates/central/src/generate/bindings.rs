//! Names for the objects of a pool. `world.units[self.0]` finds the object anew each time; where
//! some statements in a row read or change it and nothing else changes the world meanwhile, it is
//! found once: `let unit = &mut world.units[self.0];`.

use super::expr::mentions;
use super::snake;
use hashbrown::{HashMap, HashSet};
use std::ops::Range;

/// How often an object is named before it gets a name of its own.
const OFTEN: usize = 3;

/// Library methods that change what they are called on.
const CHANGING: &str = " push push_back push_front push_str pop pop_back pop_front insert remove \
    swap_remove clear retain retain_mut sort sort_by sort_by_key sort_unstable sort_unstable_by \
    extend extend_from_slice truncate drain swap reverse resize resize_with entry iter_mut get_mut \
    as_mut as_deref_mut take replace append dedup fill split_off split_at_mut values_mut last_mut \
    first_mut chunks_mut get_or_insert_with rotate_left rotate_right copy_from_slice next next_back \
    below shuffle ";

/// What the functions of the program change, by their names.
#[derive(Default)]
pub struct Changing {
    /// Those that take the world to change it.
    world: HashSet<String>,
    /// Those that only read it.
    reads: HashSet<String>,
    /// Those that change the object they run on.
    this: HashSet<String>,
}

impl Changing {
    /// Reads the head of a function.
    pub fn add(&mut self, function: &str) {
        let Some(head) = function.split('{').next().and_then(|h| h.split_once("fn ")) else { return };
        let Some((name, params)) = head.1.split_once('(') else { return };
        let name = name.split('<').next().unwrap_or(name).to_string();
        if params.contains("world: &mut World") {
            self.world.insert(name.clone());
        } else if params.contains("world: &World") {
            self.reads.insert(name.clone());
        }
        if params.starts_with("&mut self") {
            self.this.insert(name);
        }
    }

    fn method(&self, name: &str) -> bool {
        self.this.contains(name) || self.world.contains(name) || CHANGING.contains(&format!(" {name} "))
    }

    fn call(&self, name: &str) -> bool {
        self.world.contains(name) || !self.reads.contains(name)
    }
}

/// The names for the objects of one function.
pub struct Names<'a> {
    pub changing: &'a Changing,
    /// The names of the types, in small letters, by their pools.
    pub types: &'a HashMap<String, String>,
    /// What goes before each loan: rustc's complaints about it lead back here.
    pub mark: String,
    /// The names given, with what they stand for.
    given: HashMap<String, String>,
    whole: String,
}

/// A place where the code names the world.
struct Mention {
    at: usize,
    /// The object of a pool that it reaches, `world.units[self.0]`, if it does no more than that.
    object: Option<String>,
    changes: bool,
}

/// A stretch of statements in which an object can have a name.
struct Run {
    object: String,
    uses: usize,
    statements: Range<usize>,
    changes: bool,
}

/// The function `text` with names for the objects that it reaches often.
pub fn named(text: &str, changing: &Changing, types: &HashMap<String, String>, mark: String) -> String {
    let Some(open) = text.find("{\n") else { return text.to_string() };
    let Some(end) = text.rfind('}') else { return text.to_string() };
    let mut names = Names { changing, types, mark, given: HashMap::new(), whole: text.to_string() };
    let body = names.list(&text[open + 2..end]);
    format!("{}{body}{}", &text[..open + 2], &text[end..])
}

impl Names<'_> {
    /// A list of statements, and then the lists in it.
    fn list(&mut self, text: &str) -> String {
        if text.matches("world.").count() < OFTEN {
            return text.to_string();
        }
        let mut text = text.to_string();
        while let Some(new) = self.name_one(&text) {
            text = new;
        }
        for range in blocks(&text).into_iter().rev() {
            let inner = self.list(&text[range.clone()]);
            text.replace_range(range, &inner);
        }
        text
    }

    fn name_one(&mut self, text: &str) -> Option<String> {
        let statements = statements(text);
        let found: Vec<Vec<Mention>> =
            statements.iter().map(|s| self.mentions_of_world(&text[s.clone()])).collect();
        let mut objects: Vec<&String> = found.iter().flatten().filter_map(|m| m.object.as_ref()).collect();
        objects.sort();
        objects.dedup();
        let mut runs: Vec<Run> =
            objects.into_iter().flat_map(|o| self.runs(text, &statements, &found, o)).collect();
        runs.sort_by_key(|r| (std::cmp::Reverse(r.uses), r.statements.start));
        for run in runs {
            let from = statements[run.statements.start].start;
            let to = statements[run.statements.end - 1].end;
            let Some(name) = self.name_for(&run.object, &text[from..], &text[to..]) else { continue };
            let of = if run.changes { "&mut " } else { "&" };
            let inside = replaced(&text[from..to], &run.object, &name);
            let mark = &self.mark;
            return Some(format!(
                "{}let {name} = {mark}{of}{};\n{inside}{}",
                &text[..from],
                run.object,
                &text[to..]
            ));
        }
        None
    }

    /// The stretches of statements in which `object` can be lent.
    fn runs(
        &self,
        text: &str,
        statements: &[Range<usize>],
        found: &[Vec<Mention>],
        object: &str,
    ) -> Vec<Run> {
        let place = place_of(object);
        // Where it already has a name, that one starts anew.
        let ends = [format!("&{object};"), format!("&mut {object};")];
        let has_name = |s: &str| s.starts_with("let ") && ends.iter().any(|e| s.trim_end().ends_with(&**e));
        let mut out = Vec::new();
        for only in [false, true] {
            // Either nothing changes the world, or nothing but the object is reached in it.
            let fits = |i: usize| {
                let mine = |m: &Mention| m.object.as_deref() == Some(object);
                found[i].iter().all(|m| if only { mine(m) } else { !m.changes })
                    && !has_name(&text[statements[i].clone()])
                    && (place == "self" || !binds(&text[statements[i].clone()], place))
            };
            let mut i = 0;
            while i < statements.len() {
                if !fits(i) {
                    i += 1;
                    continue;
                }
                let start = i;
                while i < statements.len() && fits(i) {
                    i += 1;
                }
                let uses =
                    |j: &usize| found[*j].iter().filter(|m| m.object.as_deref() == Some(object)).count();
                let used: Vec<usize> = (start..i).filter(|j| uses(j) > 0).collect();
                let total: usize = used.iter().map(uses).sum();
                let (Some(first), Some(last)) = (used.first(), used.last()) else { continue };
                // A single statement with blocks: the name goes into the block that uses it.
                if total < OFTEN || first == last && self.in_blocks(&text[statements[*first].clone()], object)
                {
                    continue;
                }
                let changes = used.iter().any(|j| found[*j].iter().any(|m| m.changes));
                let (uses, statements) = (total, *first..last + 1);
                out.push(Run { object: object.to_string(), uses, statements, changes });
            }
        }
        out
    }

    /// Whether the object is only reached inside of one block of the statement.
    fn in_blocks(&self, statement: &str, object: &str) -> bool {
        blocks(statement)
            .iter()
            .any(|b| statement[b.clone()].matches(object).count() == statement.matches(object).count())
    }

    /// A name that says what the object is. `rest` is what follows in its list, and `after` what
    /// comes once the name is gone.
    fn name_for(&mut self, object: &str, rest: &str, after: &str) -> Option<String> {
        let place = place_of(object);
        if place != "self" && !mentions(&rest.replace(object, ""), place) && !after.contains(object) {
            return Some(place.to_string());
        }
        let pool = object.strip_prefix("world.")?.split('[').next()?;
        let of_type = self.types.get(pool).map(|t| match t.split_once('<') {
            // A list has no name of its own.
            Some((list, _)) => if list.ends_with("Map") { "entries" } else { "items" }.to_string(),
            None => snake(t),
        });
        let both = of_type
            .as_ref()
            .filter(|t| place != "self" && !place.ends_with(&***t))
            .map(|t| format!("{place}_{t}"));
        for name in of_type.into_iter().chain(both).chain(["this".to_string()]) {
            if self.given.get(&name).is_some_and(|o| o == object)
                || !self.given.contains_key(&name) && !mentions(&self.whole, &name)
            {
                self.given.insert(name.clone(), object.to_string());
                return Some(name);
            }
        }
        None
    }

    fn mentions_of_world(&self, text: &str) -> Vec<Mention> {
        let mut out = Vec::new();
        // The functions whose arguments we are in.
        let mut calls: Vec<String> = Vec::new();
        let mut at = 0;
        while at < text.len() {
            let next = skip(text, at);
            if let Some(end) = with_own_world(text, at) {
                at = end;
                continue;
            }
            match &text[at..next] {
                "(" => calls.push(word_before(text, at)),
                "[" | "{" => calls.push(String::new()),
                ")" | "]" | "}" => {
                    calls.pop();
                }
                "world" if !text[..at].ends_with('.') || text[..at].ends_with("..") => {
                    let rest = &text[next..];
                    if let Some(path) = rest.strip_prefix('.') {
                        let object = object_at(path).map(|len| format!("world.{}", &path[..len]));
                        let after = next + 1 + object.as_ref().map_or(0, |o| o.len() - "world.".len());
                        let lent = text[..at].ends_with("&mut ")
                            || calls.last().is_some_and(|c| matches!(c.as_str(), "write!" | "writeln!"));
                        out.push(Mention { at, object, changes: lent || self.changed(&text[after..]) });
                    } else if !rest.starts_with(':') && !text[..at].ends_with("let ") {
                        let changes = calls.last().is_none_or(|c| self.changing.call(c));
                        out.push(Mention { at, object: None, changes });
                    }
                }
                _ => {}
            }
            at = next;
        }
        out.sort_by_key(|m| m.at);
        out
    }

    /// Whether the code that starts with the rest of a path changes what the path leads to.
    fn changed(&self, rest: &str) -> bool {
        let mut at = 0;
        loop {
            let left = &rest[at..];
            if let Some(path) = left.strip_prefix('.') {
                let word = path.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(path.len());
                at += 1 + word;
                if rest[at..].starts_with('(') {
                    if self.changing.method(&path[..word]) {
                        return true;
                    }
                    at = closed(rest, at);
                }
            } else if left.starts_with('[') {
                at = closed(rest, at);
            } else if left.starts_with('?') {
                at += 1;
            } else {
                break;
            }
        }
        let left = rest[at..].trim_start();
        let left = left.strip_prefix(['+', '-', '*', '/', '%', '&', '|', '^']).unwrap_or(left);
        let left = left.strip_prefix("<<").or(left.strip_prefix(">>")).unwrap_or(left);
        left.starts_with("= ")
    }
}

/// `x` in `world.units[x.0]`.
fn place_of(object: &str) -> &str {
    object.split_once('[').and_then(|(_, rest)| rest.strip_suffix(".0]")).unwrap_or(object)
}

/// The length of `units[x.0]` at the start of the code, where `x` is a plain name.
fn object_at(code: &str) -> Option<usize> {
    let is_name = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_');
    let (pool, rest) = code.split_once('[')?;
    let (place, _) = rest.split_once(".0]")?;
    (is_name(pool) && is_name(place)).then_some(pool.len() + place.len() + 4)
}

/// The end of a function value whose own parameter `world` is the one at `at`: what it finds in it
/// is not what has a name out here.
fn with_own_world(text: &str, at: usize) -> Option<usize> {
    let head = text[at..].strip_prefix("world: &")?;
    let head = head.strip_prefix("mut ").unwrap_or(head).strip_prefix("World|")?;
    let mut at = text.len() - head.trim_start().len();
    if text[at..].starts_with('{') {
        return Some(closed(text, at));
    }
    while at < text.len() {
        match &text[at..skip(text, at)] {
            "(" | "[" | "{" => at = closed(text, at),
            ")" | "]" | "}" | "," | ";" => break,
            _ => at = skip(text, at),
        }
    }
    Some(at)
}

/// The code with the name for the object. A loan of the whole object is the name itself.
fn replaced(code: &str, object: &str, name: &str) -> String {
    let mut out = String::new();
    let mut rest = code;
    while let Some(i) = rest.find(object) {
        let own = rest.find("world: &").filter(|w| *w < i);
        if let Some(own) = own {
            let end = with_own_world(rest, own).unwrap_or(own + 1);
            out.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        let after = &rest[i + object.len()..];
        let whole = !after.starts_with(['.', '[']);
        let before = &rest[..i];
        let lent = if whole { before.strip_suffix("&mut ").or(before.strip_suffix('&')) } else { None };
        out.push_str(lent.unwrap_or(before));
        // What is compared is the object, not the loan.
        let compared = [" == ", " != "].iter().any(|s| before.ends_with(s) || after.starts_with(s));
        if whole && lent.is_none() && compared {
            out.push('*');
        }
        out.push_str(name);
        rest = after;
    }
    out + rest
}

/// Whether a statement gives the name to something new, or something new to the name.
fn binds(statement: &str, name: &str) -> bool {
    let mut from = 0;
    while let Some(i) = statement[from..].find(name).map(|i| i + from) {
        from = i + name.len();
        let letter = |c: char| c.is_alphanumeric() || c == '_';
        if statement[..i].ends_with(letter) || statement[from..].starts_with(letter) {
            continue;
        }
        let after = statement[from..].trim_start();
        if after.starts_with("= ") {
            return true;
        }
        let start = statement[..i].rfind([';', '{', '}']).map_or(0, |j| j + 1);
        let head = &statement[start..i];
        let pattern = |word: &str| head.rfind(word).is_some_and(|j| !head[j..].contains(" = "));
        let bars = head.matches('|').count() - 2 * head.matches("||").count();
        if pattern("let ") || head.rfind("for ").is_some_and(|j| !head[j..].contains(" in ")) || bars % 2 == 1
        {
            return true;
        }
        // The pattern of an arm.
        let line = after.split(['\n', ';']).next().unwrap_or(after);
        if line.find("=>").is_some_and(|j| !line[..j].contains(".0]")) {
            return true;
        }
    }
    false
}

fn word_before(text: &str, at: usize) -> String {
    let start = text[..at]
        .rfind(|c: char| !(c.is_alphanumeric() || c == '_' || c == '!'))
        .map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8));
    text[start..at].to_string()
}

/// Where the next piece of code starts: past a word, a text, a comment, or a single sign.
fn skip(text: &str, at: usize) -> usize {
    let rest = &text[at..];
    let first = rest.chars().next().expect("not at the end");
    let word = |s: &str| s.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(s.len());
    if first == '"' {
        let mut end = 1;
        while let Some(c) = rest[end..].chars().next() {
            end += c.len_utf8();
            match c {
                '\\' => end += rest[end..].chars().next().map_or(0, char::len_utf8),
                '"' => break,
                _ => {}
            }
        }
        return at + end;
    }
    if first == '\'' {
        // A letter, or the name of a loop.
        let mut letters = rest[1..].char_indices();
        let end = match letters.next() {
            Some((_, '\\')) => rest[3..].find('\'').map(|i| i + 4),
            Some((_, c)) if rest[1 + c.len_utf8()..].starts_with('\'') => Some(2 + c.len_utf8()),
            _ => None,
        };
        return at + end.unwrap_or(1 + word(&rest[1..]));
    }
    if rest.starts_with("/*") {
        return at + rest.find("*/").map_or(rest.len(), |i| i + 2);
    }
    if rest.starts_with("//") {
        return at + rest.find('\n').unwrap_or(rest.len());
    }
    if first.is_alphanumeric() || first == '_' {
        return at + word(rest);
    }
    at + first.len_utf8()
}

/// Past the bracket that closes the one at `at`.
pub fn closed(text: &str, at: usize) -> usize {
    let mut depth = 0;
    let mut at = at;
    while at < text.len() {
        let next = skip(text, at);
        match &text[at..next] {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            _ => {}
        }
        at = next;
        if depth == 0 {
            break;
        }
    }
    at
}

/// The statements of a list, each up to where the next one starts.
fn statements(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let first = |at: usize| at + text[at..].len() - text[at..].trim_start().len();
    let (mut start, mut at, mut depth) = (first(0), first(0), 0);
    while at < text.len() {
        let next = skip(text, at);
        let mut ends = false;
        match &text[at..next] {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" => depth -= 1,
            "}" => {
                depth -= 1;
                let after = text[next..].trim_start();
                let goes_on = ["else", ".", "?", ";", ",", "as ", "+ ", "- ", "/ ", "% ", "&&", "||"]
                    .into_iter()
                    .chain(["==", "!=", "< ", "> ", "<= ", ">= "])
                    .any(|s| after.starts_with(s))
                    || is_pattern(after);
                ends = depth == 0 && is_block(&text[start..]) && !goes_on;
            }
            ";" => ends = depth == 0,
            _ => {}
        }
        at = next;
        if ends {
            at = first(at);
            out.push(start..at);
            start = at;
        }
    }
    if start < text.len() {
        out.push(start..text.len());
    }
    out
}

/// Whether the braces before `after` are those of a pattern: `if let Self::Add { left } = it`.
fn is_pattern(after: &str) -> bool {
    ["= ", "in ", "| "].iter().any(|s| after.starts_with(s))
}

/// Whether the code starts with a statement that ends with its block.
fn is_block(code: &str) -> bool {
    let code = if code.starts_with('\'') { code.split_once(": ").map_or(code, |(_, c)| c) } else { code };
    ["if ", "for ", "while ", "loop ", "match ", "{", "else", "unsafe "].iter().any(|k| code.starts_with(k))
}

/// The lists of statements directly in the code: the insides of its blocks.
fn blocks(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    // Where what leads to a brace starts, for each bracket that is open.
    let mut heads = vec![0];
    let mut at = 0;
    while at < text.len() {
        let next = skip(text, at);
        match &text[at..next] {
            "(" | "[" => heads.push(next),
            ")" | "]" => {
                heads.pop();
                if heads.is_empty() {
                    heads.push(next);
                }
            }
            ";" | "," | "}" => *heads.last_mut().expect("one is open") = next,
            ">" if text[..at].ends_with('=') => *heads.last_mut().expect("one is open") = next,
            "=" if text[..at].ends_with(' ') && text[next..].starts_with(' ') => {
                let head = heads.last_mut().expect("one is open");
                if !is_block(text[*head..at].trim_start()) {
                    *head = next;
                }
            }
            "{" => {
                let head = text[*heads.last().expect("one is open")..at].trim_start();
                let head = head.strip_prefix("return ").unwrap_or(head);
                let head = head.strip_prefix("move ").unwrap_or(head);
                let head = match head.strip_prefix('|').and_then(|h| h.split_once('|')) {
                    Some((_, body)) => body.trim_start(),
                    None => head,
                };
                let end = closed(text, at);
                if is_pattern(text[end..].trim_start()) {
                    at = end;
                    continue;
                }
                if head.is_empty() || is_block(head) && !head.starts_with("match ") {
                    out.push(next..end - 1);
                } else {
                    let inside = blocks(&text[next..end - 1]);
                    out.extend(inside.into_iter().map(|b| b.start + next..b.end + next));
                }
                *heads.last_mut().expect("one is open") = end;
                at = end;
                continue;
            }
            _ => {}
        }
        at = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statements_end_where_rust_ends_them() {
        let text = "let a = if b { 1 } else { 2 };\nif c {\nd();\n} else {\ne(\"};\");\n}\nf('}')";
        let found: Vec<&str> = statements(text).into_iter().map(|s| text[s].trim_end()).collect();
        assert_eq!(found.len(), 3);
        assert_eq!(found[2], "f('}')");
    }

    #[test]
    fn blocks_are_not_structs_or_matches() {
        let text = "let a = A { b: 1 };\nmatch a {\nA { b } => { c(); }\n_ => d(|x| { e(x) }),\n}";
        let found: Vec<&str> = blocks(text).into_iter().map(|s| text[s].trim()).collect();
        assert_eq!(found, ["c();", "e(x)"]);
    }

    #[test]
    fn a_name_does_not_reach_into_the_next_one() {
        let mut changing = Changing::default();
        changing.add("fn ready(self, world: &World) -> bool {\n}\n");
        let types = HashMap::from([("units".to_string(), "Unit".to_string())]);
        let u = "world.units[self.0]";
        let text = format!(
            "fn step(self, world: &mut World) {{\nlet a = {u}.x + {u}.y;\n{u}.x -= 1;\nlet b = {u}.x;\n\
             let c = self.ready(world) && {u}.y > 1 && {u}.x > 2 && {u}.z > 3;\n}}\n"
        );
        let named = named(&text, &changing, &types, String::new());
        assert_eq!(named.matches("= &mut world.units[self.0];").count(), 1, "{named}");
        assert_eq!(named.matches("= &world.units[self.0];").count(), 1, "{named}");
    }

    #[test]
    fn a_function_with_a_world_of_its_own_finds_the_object_there() {
        let types = HashMap::from([("units".to_string(), "Unit".to_string())]);
        let text = "fn step(self, world: &mut World) {\nworld.units[self.0].x += world.units[self.0].dx;\n\
            world.units[self.0].speed = Rc::new(move |world: &World| world.units[self.0].x);\n}\n";
        let named = named(text, &Changing::default(), &types, String::new());
        let expected = "fn step(self, world: &mut World) {\nlet unit = &mut world.units[self.0];\n\
            unit.x += unit.dx;\nunit.speed = Rc::new(move |world: &World| world.units[self.0].x);\n}\n";
        assert_eq!(named, expected);
    }

    #[test]
    fn an_object_gets_a_name_while_nothing_else_changes_the_world() {
        let mut changing = Changing::default();
        changing.add("fn hit(self, world: &mut World) {\n}\n");
        let types = HashMap::from([("units".to_string(), "Unit".to_string())]);
        let text = "fn step(self, world: &mut World) {\nworld.units[self.0].x += world.units[self.0].dx;\n\
            world.units[self.0].y += 1;\nself.hit(world);\nworld.units[self.0].y = 0;\n}\n";
        let named = named(text, &changing, &types, String::new());
        let expected = "fn step(self, world: &mut World) {\nlet unit = &mut world.units[self.0];\n\
            unit.x += unit.dx;\nunit.y += 1;\nself.hit(world);\nworld.units[self.0].y = 0;\n}\n";
        assert_eq!(named, expected);
    }
}
