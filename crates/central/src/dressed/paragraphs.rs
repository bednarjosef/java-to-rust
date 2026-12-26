//! Empty lines between the parts of a longer block, where people have them. What decides is taken from
//! how often there is one in well-known crates between two statements of each kind: hardly ever before a
//! line that uses the `let` above it, and in most cases after a loop or before what is about something new.

use crate::generate::edits::at;
use crate::generate::syntax::{arguments, is_assignment, names_in, parsed};
use crate::visit::{self, Visit};
use hashbrown::HashSet;
use quote::ToTokens;
use syn::{Expr, Stmt};

/// Blocks of fewer lines are read at one glance.
const SEVERAL: usize = 10;

/// From here on, a block has empty lines also where the two parts have something to do with each other.
const LONG: usize = 20;

/// The program with these lines, if any of its blocks is long enough. It has to be as rustfmt has it.
pub fn spaced(text: &str) -> Option<String> {
    let file = parsed(text)?;
    let ends = text.match_indices('\n').map(|(i, _)| i).collect();
    let mut found = Paragraphs { ends, before: Vec::new() };
    found.visit_file(&file);
    let mut before = found.before;
    before.sort_unstable();
    before.dedup();
    let mut out = String::with_capacity(text.len() + before.len());
    let mut from = 0;
    for place in &before {
        let line = text[..*place].rfind('\n').map_or(0, |n| n + 1);
        out.push_str(&text[from..line]);
        if !out.ends_with("\n\n") {
            out.push('\n');
        }
        from = line;
    }
    out.push_str(&text[from..]);
    (!before.is_empty()).then_some(out)
}

/// What a statement looks like to who reads over it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    /// `let x = 3;`
    Let,
    /// One that takes several lines.
    LongLet,
    /// A test that leaves: `if done { return; }`.
    Guard,
    /// Any other thing with a block of its own.
    Block,
    Assert,
    /// All else, on one line or on several.
    Line,
    Lines,
}

struct Paragraphs {
    /// Where the lines of the text end.
    ends: Vec<usize>,
    /// The places that begin a paragraph.
    before: Vec<usize>,
}

impl Paragraphs {
    fn line(&self, place: usize) -> usize {
        self.ends.partition_point(|end| *end < place)
    }

    fn look(&self, s: &Stmt) -> Look {
        let part = at(s);
        let several = self.line(part.start) != self.line(part.end);
        let line = if several { Look::Lines } else { Look::Line };
        match s {
            Stmt::Local(l) if l.init.as_ref().is_some_and(|i| i.diverge.is_some()) && several => Look::Guard,
            Stmt::Local(_) if several => Look::LongLet,
            Stmt::Local(_) | Stmt::Item(_) => Look::Let,
            Stmt::Macro(m) if is_assert(&m.mac) => Look::Assert,
            Stmt::Expr(Expr::Macro(m), _) if is_assert(&m.mac) => Look::Assert,
            Stmt::Expr(Expr::If(i), _) if several => {
                let leaves = match i.then_branch.stmts.last() {
                    Some(Stmt::Expr(e, _)) => {
                        matches!(e, Expr::Return(_) | Expr::Break(_) | Expr::Continue(_))
                    }
                    _ => false,
                };
                if leaves && i.else_branch.is_none() { Look::Guard } else { Look::Block }
            }
            Stmt::Expr(e, _) if several && has_block(e) => Look::Block,
            _ => line,
        }
    }

    /// Finds where the paragraphs of a block begin.
    fn divide(&mut self, stmts: &[Stmt]) {
        let (Some(first), Some(last)) = (stmts.first(), stmts.last()) else { return };
        let lines = self.line(at(last).end) + 1 - self.line(at(first).start);
        if lines < SEVERAL {
            return;
        }
        let long = lines >= LONG;
        // What the paragraph has names for, and how many statements it has.
        let mut known = HashSet::new();
        let mut size = 0;
        let mut before = None;
        for s in stmts {
            let look = self.look(s);
            if let Some(before) = before
                && size > 0
            {
                let mut names = HashSet::new();
                names_in(s.to_token_stream(), &mut names);
                let uses = !names.is_disjoint(&known);
                if is_new(before, look, uses, long, size) {
                    self.before.push(at(s).start);
                    known.clear();
                    size = 0;
                }
            }
            match s {
                Stmt::Local(l) => {
                    names_in(l.pat.to_token_stream(), &mut known);
                    // `Some(x)` and `mut x` give a name to `x` alone.
                    known.retain(|name: &String| {
                        name.starts_with(|c: char| c.is_lowercase()) && name != "mut"
                    });
                }
                Stmt::Expr(e, _) => known.extend(changed(e)),
                _ => {}
            }
            size += 1;
            before = Some(look);
        }
    }
}

/// The name of what a line changes: `count` for `self.count += 1;` and for `count.push(1);`.
fn changed(e: &Expr) -> Option<String> {
    match e {
        Expr::Assign(a) => changed(&a.left),
        Expr::Binary(b) if is_assignment(&b.op) => changed(&b.left),
        Expr::Field(f) => Some(f.member.to_token_stream().to_string()),
        Expr::Index(i) => changed(&i.expr),
        Expr::MethodCall(m) => changed(&m.receiver).filter(|name| name != "self"),
        Expr::Path(p) => p.path.get_ident().map(ToString::to_string),
        Expr::Unary(u) => changed(&u.expr),
        _ => None,
    }
}

/// Whether a statement begins a paragraph after the one before it.
fn is_new(before: Look, look: Look, uses: bool, long: bool, size: usize) -> bool {
    use Look::{Assert, Block, Guard, Let, Line, Lines, LongLet};
    match (before, look) {
        // Several tests of what comes in stand together.
        (Guard, Guard) | (Assert, Assert) => false,
        (Block | Guard, Let | LongLet) => true,
        (Block | Guard | Assert, _) => !uses,
        (LongLet, Block | Guard) => long || !uses,
        (LongLet, LongLet | Let) => long && !uses,
        (LongLet, _) => !uses,
        (Let, Block | Guard) => !uses,
        (Let, _) => false,
        (Line | Lines, LongLet) => true,
        (Line | Lines, Block | Guard) => !uses,
        (Line, Let) => !uses && size > 1,
        (Lines, Let) => !uses,
        (Line | Lines, _) => false,
    }
}

fn is_assert(m: &syn::Macro) -> bool {
    m.path.get_ident().is_some_and(|i| i.to_string().contains("assert"))
}

fn has_block(e: &Expr) -> bool {
    matches!(
        e,
        Expr::Block(_)
            | Expr::ForLoop(_)
            | Expr::If(_)
            | Expr::Loop(_)
            | Expr::Match(_)
            | Expr::Unsafe(_)
            | Expr::While(_)
    )
}

impl<'a> Visit<'a> for Paragraphs {
    fn visit_block(&mut self, b: &'a syn::Block) {
        self.divide(&b.stmts);
        visit::visit_block(self, b);
    }

    fn visit_macro(&mut self, m: &'a syn::Macro) {
        for e in arguments(m).into_iter().flatten() {
            self.visit_expr(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_block_has_paragraphs() {
        let text = "fn run(items: &[i32]) -> i32 {\n    if items.is_empty() {\n        return 0;\n    }\n    let mut sum = 0;\n    for item in items {\n        sum += item;\n    }\n    let name = \"x\";\n    println!(\"{name}\");\n    sum\n}\n";
        let new = "fn run(items: &[i32]) -> i32 {\n    if items.is_empty() {\n        return 0;\n    }\n\n    let mut sum = 0;\n    for item in items {\n        sum += item;\n    }\n\n    let name = \"x\";\n    println!(\"{name}\");\n    sum\n}\n";
        assert_eq!(spaced(text).as_deref(), Some(new));
    }

    #[test]
    fn a_short_one_has_none() {
        let text = "fn run(items: &[i32]) -> i32 {\n    let mut sum = 0;\n    for item in items {\n        sum += item;\n    }\n    sum\n}\n";
        assert_eq!(spaced(text), None);
    }
}
