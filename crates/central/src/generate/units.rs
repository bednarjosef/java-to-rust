//! The parts of a function that a step changed one by one: what stands between two brackets of its
//! code, where nothing around it is different. Rustc can refuse one of them and take the others.

use super::edits::{At, Edits};
use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// A part as it was, and as it is now.
type Unit = (At, At);

/// A function before and after a step.
pub struct Units {
    old: String,
    new: String,
    all: Vec<Unit>,
    /// Which of them are as they were.
    stay: Vec<bool>,
}

/// What the code has between two brackets: each piece of it, and in place of `{ .. }` where that is.
enum Piece {
    Token(String),
    Block(TokenStream, At),
}

fn pieces(code: TokenStream, out: &mut Vec<Piece>) {
    for t in code {
        match t {
            TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => {
                let at = g.span().byte_range();
                out.push(Piece::Block(g.stream(), at));
            }
            TokenTree::Group(g) => {
                let (open, close) = match g.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Bracket => ("[", "]"),
                    _ => ("", ""),
                };
                out.push(Piece::Token(open.to_string()));
                pieces(g.stream(), out);
                out.push(Piece::Token(close.to_string()));
            }
            t => out.push(Piece::Token(t.to_string())),
        }
    }
}

/// Finds what is different within `old` and `new`, whether they are different themselves.
fn differ(old: TokenStream, new: TokenStream, out: &mut Vec<Unit>) -> bool {
    let of = |code| {
        let mut all = Vec::new();
        pieces(code, &mut all);
        all
    };
    let (old, new) = (of(old), of(new));
    let same = |(a, b): (&Piece, &Piece)| match (a, b) {
        (Piece::Token(a), Piece::Token(b)) => a == b,
        (Piece::Block(..), Piece::Block(..)) => true,
        _ => false,
    };
    if old.len() != new.len() || !old.iter().zip(&new).all(same) {
        return true;
    }
    for pair in old.into_iter().zip(new) {
        if let (Piece::Block(a, before), Piece::Block(b, after)) = pair
            && differ(a, b, out)
        {
            out.push((before, after));
        }
    }
    false
}

impl Units {
    /// The parts of a function that are different, if there are several.
    pub fn new(old: &str, new: &str) -> Option<Units> {
        let mut all = Vec::new();
        if differ(old.parse().ok()?, new.parse().ok()?, &mut all) || all.len() < 2 {
            return None;
        }
        let stay = vec![false; all.len()];
        Some(Units { old: old.to_string(), new: new.to_string(), all, stay })
    }

    /// The function with some parts as they were.
    pub fn text(&self) -> String {
        let mut edits = Edits::new(&self.new);
        for ((before, after), _) in self.all.iter().zip(&self.stay).filter(|(_, stay)| **stay) {
            edits.put(after.clone(), &self.old[before.clone()]);
        }
        edits.rendered(&(0..self.new.len()))
    }

    /// Leaves the parts as they were that have one of the places in [`Units::text`]. Whether there is
    /// one, and still another that is new.
    pub fn without(&mut self, places: &[usize]) -> bool {
        let mut found = false;
        // How much longer the text is than the new one, up to a part.
        let mut moved = 0;
        let mut stay = self.stay.clone();
        for (i, (before, after)) in self.all.iter().enumerate() {
            let len = if self.stay[i] { before.len() } else { after.len() };
            let start = after.start as isize + moved;
            let here = start as usize..start as usize + len;
            if !self.stay[i] && places.iter().any(|p| here.contains(p)) {
                stay[i] = true;
                found = true;
            }
            moved += len as isize - after.len() as isize;
        }
        self.stay = stay;
        found && self.stay.iter().any(|s| !s)
    }
}

#[cfg(test)]
mod tests {
    use super::Units;

    #[test]
    fn each_block_that_is_different_is_a_part() {
        let old = "fn f(a: i32) -> i32 { match a { 1 => { let b = a; b } 2 => { g(a); a } _ => { a - 0 } } }";
        let new = "fn f(a: i32) -> i32 { match a { 1 => { a } 2 => { g(a); a } _ => { a } } }";
        let mut units = Units::new(old, new).expect("two of them are different");
        assert_eq!(units.text(), new);
        assert!(units.without(&[new.find("_ => { a }").unwrap() + 7]));
        let mixed = "fn f(a: i32) -> i32 { match a { 1 => { a } 2 => { g(a); a } _ => { a - 0 } } }";
        assert_eq!(units.text(), mixed);
        // A place that is in none of them, and one in the last one that is left.
        assert!(!units.without(&[3]));
        assert!(!units.without(&[mixed.find("1 => { a }").unwrap() + 7]));
        assert_eq!(units.text(), old);
        // What is around them is different as well.
        assert!(Units::new(old, &new.replace("match a", "match b")).is_none());
    }
}
