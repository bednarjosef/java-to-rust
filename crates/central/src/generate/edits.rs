//! Changes to a text, each at a place in it as it was.

use std::ops::Range;

pub type At = Range<usize>;

pub use super::ends::at;

struct Edit {
    at: At,
    text: String,
}

pub struct Edits<'a> {
    text: &'a str,
    list: Vec<Edit>,
}

impl<'a> Edits<'a> {
    pub fn new(text: &'a str) -> Edits<'a> {
        Edits { text, list: Vec::new() }
    }

    pub fn put(&mut self, at: At, text: impl Into<String>) {
        self.list.push(Edit { at, text: text.into() });
    }

    /// Puts something else in the place of a part, whatever has changed in it.
    pub fn instead(&mut self, part: At, text: impl Into<String>) {
        self.list.retain(|e| e.at.start < part.start || e.at.end > part.end);
        self.put(part, text);
    }

    /// Makes the changes of the other as well.
    pub fn append(&mut self, other: Edits<'a>) {
        self.list.extend(other.list);
    }

    /// Leaves out a statement, and its line.
    pub fn without(&mut self, part: At) {
        let line = usize::from(self.text[part.end..].starts_with('\n'));
        self.instead(part.start..part.end + line, "");
    }

    /// What is to be changed, and into what.
    pub fn into_list(self) -> impl Iterator<Item = (At, String)> {
        self.list.into_iter().map(|e| (e.at, e.text))
    }

    /// The text as it was.
    pub fn all(&self) -> &'a str {
        self.text
    }

    /// The part of the text as it was.
    pub fn text(&self, part: &At) -> &'a str {
        &self.text[part.clone()]
    }

    /// The part of the text with the changes in it.
    pub fn rendered(&self, part: &At) -> String {
        let inside = |e: &&Edit| part.start <= e.at.start && e.at.end <= part.end;
        let mut edits: Vec<&Edit> = self.list.iter().filter(inside).collect();
        // What is put in at a place comes before what is there; of what is replaced, the widest
        // counts.
        edits.sort_by_key(|e| {
            let new = e.at.is_empty();
            (e.at.start, !new, if new { 0 } else { usize::MAX - e.at.end })
        });
        let (mut out, mut from) = (String::new(), part.start);
        for e in edits {
            if e.at.start < from {
                continue;
            }
            out.push_str(&self.text[from..e.at.start]);
            out.push_str(&e.text);
            from = e.at.end;
        }
        out.push_str(&self.text[from..part.end]);
        out
    }
}
